#!/bin/sh
# 使用 QQ 官方机器人 OpenAPI v2 向指定群发送「主动」Markdown 消息
# 依赖: /bin/sh + curl（无 jq / python / node / sed / awk），兼容 GitHub Actions
#
# 必填环境变量:
#   QQ_APP_ID         开放平台机器人 AppID
#   QQ_CLIENT_SECRET  开放平台 ClientSecret
#   QQ_GROUP_OPENID   群 OpenID（不是 QQ 群号，来自官方事件回调）
#   QQ_MD_CONTENT     Markdown 正文，多行请用真实换行（非字面 \n）
# 可选:
#   QQ_API_BASE       默认 https://api.bot.qq.com
# 也可用第 1 个位置参数传 Markdown 正文（QQ_MD_CONTENT 优先）
set -eu

API_BASE=${QQ_API_BASE:-https://api.bot.qq.com}
APP_ID=${QQ_APP_ID:-}
SECRET=${QQ_CLIENT_SECRET:-}
GROUP=${QQ_GROUP_OPENID:-}
MD=${QQ_MD_CONTENT:-${1:-}}

[ -n "$APP_ID" ]  || { echo '缺少 QQ_APP_ID' >&2; exit 1; }
[ -n "$SECRET" ]  || { echo '缺少 QQ_CLIENT_SECRET' >&2; exit 1; }
[ -n "$GROUP" ]   || { echo '缺少 QQ_GROUP_OPENID' >&2; exit 1; }
[ -n "$MD" ]      || { echo '缺少 QQ_MD_CONTENT' >&2; exit 1; }

NL=$(printf '\nX');  NL=${NL%X}
CR=$(printf '\rX');  CR=${CR%X}
TAB=$(printf '\tX'); TAB=${TAB%X}
DQ='"'
BS='\'

# 纯 sh 的 JSON 字符串转义（逐字符，含中文/换行/引号/反斜杠）
json_escape() {
  je_s=$1
  je_out=
  while [ -n "$je_s" ]; do
    je_c=${je_s%"${je_s#?}"}
    je_s=${je_s#?}
    case $je_c in
      "$DQ")   je_out="$je_out\\\"" ;;
      "$BS")   je_out="$je_out\\\\" ;;
      "$NL")   je_out="$je_out\\n" ;;
      "$CR")   je_out="$je_out\\r" ;;
      "$TAB")  je_out="$je_out\\t" ;;
      *)       je_out="$je_out$je_c" ;;
    esac
  done
  printf '%s' "$je_out"
}

# 去掉 JSON 空白，便于用参数展开提取字段（token / 数字本身不含空白）
strip_ws() {
  sw=$1
  while :; do
    case $sw in
      *' '*)     sw=${sw%% *}${sw#* } ;;
      *"$NL"*)   sw=${sw%%"$NL"*}${sw#*"$NL"} ;;
      *"$CR"*)   sw=${sw%%"$CR"*}${sw#*"$CR"} ;;
      *"$TAB"*)  sw=${sw%%"$TAB"*}${sw#*"$TAB"} ;;
      *) break ;;
    esac
  done
  printf '%s' "$sw"
}

# curl 统一封装: 末尾追加真实换行 + HTTP 状态码，纯 sh 拆分
http_post() {
  hp_url=$1; hp_auth=$2; hp_body=$3
  if [ -n "$hp_auth" ]; then
    curl -sS --max-time 20 -X POST \
      -H "Authorization: $hp_auth" \
      -H 'Content-Type: application/json; charset=utf-8' \
      -d "$hp_body" -w "$NL%{http_code}" "$hp_url"
  else
    curl -sS --max-time 20 -X POST \
      -H 'Content-Type: application/json; charset=utf-8' \
      -d "$hp_body" -w "$NL%{http_code}" "$hp_url"
  fi
}

split_http() {  # $1=原始响应, 结果写入 HTTP_CODE / HTTP_BODY
  sh_raw=$1
  HTTP_CODE=${sh_raw##*"$NL"}
  HTTP_BODY=${sh_raw%"$NL"*}
  case $HTTP_CODE in
    2??) : ;;
    *) echo "HTTP $HTTP_CODE: $HTTP_BODY" >&2; exit 1 ;;
  esac
}

# ---------- 1. 获取 access_token ----------
APP_ID_JSON=$(json_escape "$APP_ID")
SECRET_JSON=$(json_escape "$SECRET")
token_raw=$(http_post "$API_BASE/app/getAppAccessToken" '' \
  "{\"appId\":\"$APP_ID_JSON\",\"clientSecret\":\"$SECRET_JSON\"}")
split_http "$token_raw"
tok=$(strip_ws "$HTTP_BODY")
case $tok in
  *'"code"'*) echo "获取 access_token 失败: $HTTP_BODY" >&2; exit 1 ;;
esac
TOKEN=${tok#*'"access_token":"'}
TOKEN=${TOKEN%%'"'*}
case $TOKEN in
  ''|*'{'*|*'"'*) echo "无法解析 access_token: $HTTP_BODY" >&2; exit 1 ;;
esac

# ---------- 2. 主动消息: msg_type=2 + markdown.content ----------
# 主动消息不带 msg_id / event_id / msg_seq / is_wakeup；且不能同时传 content
BODY="{\"msg_type\":2,\"markdown\":{\"content\":\"$(json_escape "$MD")\"}}"
send_raw=$(http_post "$API_BASE/v2/groups/$GROUP/messages" "QQBot $TOKEN" "$BODY")
split_http "$send_raw"
s=$(strip_ws "$HTTP_BODY")
case $s in
  *'"err_code"'*) echo "发送失败: $HTTP_BODY" >&2; exit 1 ;;
esac
case $s in
  *'"code":0'*) : ;;
  *'"code"'*)   echo "发送失败: $HTTP_BODY" >&2; exit 1 ;;
esac

echo "Markdown 主动消息已发送到群 $GROUP"
if [ -n "$HTTP_BODY" ]; then echo "响应: $HTTP_BODY"; fi
