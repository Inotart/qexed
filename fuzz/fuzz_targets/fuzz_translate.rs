#![cfg_attr(not(windows), no_main)]
// libFuzzer 目标：779 权威线格式帧切分与 PacketTranslator 透传钩子（不 panic）
#[cfg(feature = "libfuzzer")]
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    qexed_fuzz::fuzz_translate(data);
});

// Windows/MSVC 下 libFuzzer 不链接 C++ `main`，会报 LNK1561，因此提供回退 main；
// CI（Ubuntu + nightly）由 libFuzzer 自身提供 main，不受影响。
#[cfg(all(feature = "libfuzzer", windows))]
fn main() {
    qexed_fuzz::fuzz_translate(&[]);
}
