"""生成「扁平化社区 Yarn 映射」：把所有官方混淆类映射到同一包 net/minecraft/community，
彻底消除 Yarn 跨包拆分导致的 VerifyError / IllegalAccessError；成员名沿用 Yarn named。
同时输出 flat-index-<V>.properties：Yarn named 类名 -> 扁平类名，供驱动反射翻译。
"""
import os, re, sys, zipfile, collections, tempfile
from pathlib import Path

HEADLESS_CLIENT = Path(__file__).resolve().parents[2]
WORK = os.environ.get('QEXED_COMMUNITY_WORK') or os.path.join(tempfile.gettempdir(), 'opencode', 'community')
MAPS = os.path.join(WORK, 'mappings')
OUT = str(HEADLESS_CLIENT / 'build' / 'community-libs')
RT = str(HEADLESS_CLIENT / 'build' / 'runtime-libs')

# 各版本对应的社区映射源（精确 Yarn 优先；无精确 Yarn 时用最近补丁 Yarn；1.13/1.13.1/1.14 用精确 MCP）
YARN = {
    '1.7.2': '1.7.2+build.604', '1.7.10': '1.7.10+build.603',
    '1.8': '1.8+build.604',
    '1.9': '1.9.4+build.604', '1.9.1': '1.9.4+build.604', '1.9.2': '1.9.4+build.604',
    '1.9.3': '1.9.4+build.604', '1.10': '1.10.2+build.604',
    '1.11': '1.11.2+build.604', '1.11.1': '1.11.2+build.604',
    '1.12': '1.12.2+build.604', '1.12.1': '1.12.2+build.604', '1.12.2': '1.12.2+build.604',
    '1.13': '1.13.2+build.604', '1.13.1': '1.13.2+build.604', '1.13.2': '1.13.2+build.604',
    '1.14': '1.14+build.21', '1.14.1': '1.14.1+build.10', '1.14.2': '1.14.2+build.7',
    '1.14.3': '1.14.3+build.13',
}
MCP = {'1.13': 'mcp-1.13.tiny', '1.13.1': 'mcp-1.13.1.tiny'}


def read_yarn_aliases(path):
    """从 Yarn tiny 提取 intermediary `method_/field_#####` -> named 名称别名。"""
    alias = {}
    with open(path, encoding='utf-8') as f:
        head = [x.strip() for x in f.readline().split('\t')]
        if 'intermediary' not in head or 'named' not in head:
            return alias
        ii, ni = head.index('intermediary'), head.index('named')
        for line in f:
            p = line.rstrip('\n').split('\t')
            if p[0] not in ('METHOD', 'FIELD') or len(p) <= max(ii, ni) + 2:
                continue
            inter, named = p[ii + 2], p[ni + 2]
            if (inter.startswith('method_') or inter.startswith('field_')) and not named.startswith(('method_', 'field_')):
                alias[inter] = named
    return alias


def read_yarn(path):
    """返回 (class_obf->named, method_key->named, field_key->named, named->obf class)"""
    classes, methods, fields = {}, {}, {}
    with open(path, encoding='utf-8') as f:
        head = [x.strip() for x in f.readline().split('\t')]
        assert head[0].startswith('v1') and 'official' in head and 'named' in head, head
        ci, ni = head.index('official'), head.index('named')
        for line in f:
            p = line.rstrip('\n').split('\t')
            if p[0] == 'CLASS':
                classes[p[ci]] = p[ni]
            elif p[0] == 'METHOD' and len(p) > ni + 2:
                # Tiny v1: METHOD owner desc <各命名空间成员名...>，按 head 顺序取 named 列
                methods[(p[1], p[2], p[3])] = p[ni + 2]
            elif p[0] == 'FIELD' and len(p) > ni + 2:
                fields[(p[1], p[2], p[3])] = p[ni + 2]
    return classes, methods, fields


def read_mcp(path):
    """MCP 2-namespace tiny: v1 official named"""
    classes, methods, fields = {}, {}, {}
    with open(path, encoding='utf-8') as f:
        head = f.readline().split('\t')
        assert head[0].startswith('v1'), head
        for line in f:
            p = line.rstrip('\n').split('\t')
            if p[0] == 'CLASS' and len(p) >= 3:
                classes[p[1]] = p[2]
    # MCP 转换文件无描述符，只使用其类名（成员名仍取带描述符的 Yarn tiny）
    return classes, {}, {}


def sanitize(s):
    return re.sub(r'[^A-Za-z0-9_$]', '_', s)


def build(version):
    client = os.path.join(RT, version, f'client-{version}.jar')
    if not os.path.isfile(client):
        client = os.path.join(WORK, 'runtime-libs', version, f'client-{version}.jar')
    if not os.path.isfile(client):
        raise FileNotFoundError(client)
    with zipfile.ZipFile(client) as z:
        jar_classes = sorted(n[:-6] for n in z.namelist()
                             if n.endswith('.class') and not n.startswith('META-INF/'))

    yarn_path = os.path.join(MAPS, YARN[version] + '.tiny')
    y_cls, y_meth, y_field = read_yarn(yarn_path)
    mcp_path = os.path.join(WORK, MCP[version]) if version in MCP else None
    m_cls, m_meth, m_field = read_mcp(mcp_path) if mcp_path else (y_cls, y_meth, y_field)

    # 收集所有类的扁平名；同一扁平名冲突时加数字后缀，但保留内部类与外层的绑定
    used = set()
    flat = {}       # obf -> flat FQN
    def allocate(obf, preferred):
        simple = sanitize(preferred.split('/')[-1])
        base = simple
        i = 2
        while base in used:
            base = f'{simple}_{i}'
            i += 1
        used.add(base)
        flat[obf] = 'net/minecraft/community/' + base
        return flat[obf]

    # 外层类先分配（按 Yarn named 排序保证跨版本确定性）
    outer = [c for c in jar_classes if '$' not in c]
    inner = [c for c in jar_classes if '$' in c]
    for obf in sorted(outer, key=lambda c: y_cls.get(c, c)):
        pref = y_cls.get(obf) or m_cls.get(obf) or ('Obf_' + obf)
        allocate(obf, pref)
    # 内部类：若外层同名映射已存在则跟着外层走，否则独立分配
    for obf in sorted(inner):
        if '$' in obf:
            o_obf, rest = obf.split('$', 1)
            o_named = y_cls.get(o_obf) or m_cls.get(o_obf)
            if o_obf in flat and o_named:
                y_inner = y_cls.get(obf)
                m_inner = m_cls.get(obf)
                suffix = None
                if y_inner and o_named + '$' in y_inner:
                    suffix = y_inner[len(o_named):]
                elif m_inner and o_named + '$' in m_inner:
                    suffix = m_inner[len(o_named):]
                else:
                    suffix = '$' + rest
                flat[obf] = flat[o_obf] + sanitize(suffix)
                continue
        pref = y_cls.get(obf) or m_cls.get(obf) or ('Obf_' + sanitize(obf))
        allocate(obf, pref)

    # 生成扁平 Tiny v1：CLASS 覆盖 jar 全部类；METHOD/FIELD 仅保留跨类一致的多数派命名，
    # 避免跨补丁版本 obf 继承差异导致 TinyRemapper 报 Unfixable conflicts。
    lines = ['v1\tofficial\tnamed']
    for obf in jar_classes:
        lines.append(f'CLASS\t{obf}\t{flat[obf]}')
    cls_set = set(jar_classes)
    merged_meth = dict(y_meth)
    for k, v in m_meth.items():
        merged_meth.setdefault(k, v)
    merged_field = dict(y_field)
    for k, v in m_field.items():
        merged_field.setdefault(k, v)
    CRITICAL = {
        'ClientConnection', 'NetworkState', 'NetworkSide', 'Packet', 'PacketListener',
        'ClientQueryPacketListener', 'ClientLoginPacketListener', 'ClientPlayPacketListener',
        'HandshakeC2SPacket', 'QueryRequestC2SPacket', 'QueryPingC2SPacket', 'QueryPongC2SPacket',
        'QueryResponseC2SPacket', 'LoginHelloC2SPacket', 'LoginKeyC2SPacket',
        'LoginCompressionS2CPacket', 'LoginSuccessS2CPacket', 'LoginDisconnectS2CPacket',
        'GameJoinS2CPacket', 'KeepAliveS2CPacket', 'KeepAliveC2SPacket', 'ServerMetadata',
        'Text', 'NetworkEncryptionUtils', 'SharedConstants', 'Bootstrap',
    }
    def weight(owner, named):
        # 网络栈/文本/服务端的命名优先；驱动关键类额外加权，避免同名 obf 成员的多数票覆盖。
        w = 1
        if named and (named.startswith('net/minecraft/network/')
                      or named.startswith('net/minecraft/text/')
                      or named.startswith('net/minecraft/server/ServerMetadata')
                      or named.startswith('net/minecraft/util/')
                      or '/network/' in named):
            w = 1000
        if named and named.rsplit('/', 1)[-1].split('$')[0] in CRITICAL:
            w += 1000
        return w
    meth_votes = collections.defaultdict(collections.Counter)
    for (owner, desc, obf_name), named in merged_meth.items():
        if owner in cls_set:
            meth_votes[(obf_name, desc)][named] += weight(owner, y_cls.get(owner) or m_cls.get(owner))
    field_votes = collections.defaultdict(collections.Counter)
    for (owner, desc, obf_name), named in merged_field.items():
        if owner in cls_set:
            field_votes[(obf_name, desc)][named] += weight(owner, y_cls.get(owner) or m_cls.get(owner))
    meth_consensus = {k: c.most_common(1)[0][0] for k, c in meth_votes.items()}
    field_consensus = {k: c.most_common(1)[0][0] for k, c in field_votes.items()}
    exact_yarn = YARN[version].startswith(version + '+')
    # 精确 Yarn 版本直接采用逐类映射（无冲突）；跨补丁回退版本用加权共识避免继承冲突。
    if exact_yarn:
        for (owner, desc, obf_name), named in sorted(merged_meth.items()):
            if owner in cls_set:
                lines.append(f'METHOD\t{owner}\t{desc}\t{obf_name}\t{named}')
        for (owner, desc, obf_name), named in sorted(merged_field.items()):
            if owner in cls_set:
                lines.append(f'FIELD\t{owner}\t{desc}\t{obf_name}\t{named}')
    else:
        for (owner, desc, obf_name), named in sorted(merged_meth.items()):
            if owner in cls_set and meth_consensus.get((obf_name, desc)) == named:
                lines.append(f'METHOD\t{owner}\t{desc}\t{obf_name}\t{named}')
        for (owner, desc, obf_name), named in sorted(merged_field.items()):
            if owner in cls_set and field_consensus.get((obf_name, desc)) == named:
                lines.append(f'FIELD\t{owner}\t{desc}\t{obf_name}\t{named}')

    out_dir = os.path.join(OUT, version)
    os.makedirs(out_dir, exist_ok=True)
    tiny_out = os.path.join(WORK, f'flat-{version}.tiny')
    with open(tiny_out, 'w', encoding='utf-8', newline='\n') as f:
        f.write('\n'.join(lines) + '\n')

    # 索引：class:/rev:/method:/field: 四类条目，供驱动反射翻译
    index = {}
    for obf, fq in flat.items():
        index['class.' + obf.replace('/', '.')] = fq.replace('/', '.')
        names = {y_cls.get(obf), m_cls.get(obf)}
        for named in names:
            if named:
                index['class.' + named.replace('/', '.')] = fq.replace('/', '.')
        index['rev.' + fq.replace('/', '.')] = ','.join(sorted(n.replace('/', '.') for n in names if n))
    # 成员级：按 Yarn 原始 named 名解析到 flat jar 中实际成员名
    for (owner, desc, obf_name), named in merged_meth.items():
        y_owner = y_cls.get(owner)
        if y_owner and owner in flat and (exact_yarn or (obf_name, desc) in meth_consensus):
            flat_owner = flat[owner].replace('/', '.')
            flat_name = named if exact_yarn else meth_consensus[(obf_name, desc)]
            key = 'method.' + y_owner.replace('/', '.') + '.' + named
            index.setdefault(key, flat_name)
            index.setdefault('revmethod.' + flat_owner + '.' + flat_name, named)
    for (owner, desc, obf_name), named in merged_field.items():
        y_owner = y_cls.get(owner)
        if y_owner and owner in flat and (exact_yarn or (obf_name, desc) in field_consensus):
            flat_name = named if exact_yarn else field_consensus[(obf_name, desc)]
            key = 'field.' + y_owner.replace('/', '.') + '.' + named
            index.setdefault(key, flat_name)
    # 同代际 Yarn 的 method_/field_ 编号别名（较新 build 补齐早期 build 未命名的成员）
    major_minor = '.'.join(version.split('.')[:2])
    for fn in sorted(os.listdir(MAPS)):
        if not fn.endswith('.tiny') or not fn.startswith(major_minor + '.'):
            continue
        for inter, named in read_yarn_aliases(os.path.join(MAPS, fn)).items():
            index['alias.' + inter] = named
    idx_out = os.path.join(out_dir, f'flat-index-{version}.properties')
    with open(idx_out, 'w', encoding='utf-8', newline='\n') as f:
        for k, v in sorted(index.items()):
            f.write(f'{k}={v}\n')
    print(f'{version}: classes={len(flat)} tiny={len(lines)} index={len(index)} out={tiny_out}')


if __name__ == '__main__':
    for v in sys.argv[1:]:
        build(v)
