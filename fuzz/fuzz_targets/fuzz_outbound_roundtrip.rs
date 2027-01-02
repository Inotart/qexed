#![cfg_attr(not(windows), no_main)]
// libFuzzer 目标：`cargo +nightly fuzz run fuzz_outbound_roundtrip -F libfuzzer -- -rss_limit_mb=2048`
#[cfg(feature = "libfuzzer")]
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    qexed_fuzz::fuzz_outbound_roundtrip(data);
});

// Windows/MSVC ??? libFuzzer ? C++ `main`?LNK1561??????????????
// CI?Ubuntu + nightly??? libFuzzer ???? main????????
#[cfg(all(feature = "libfuzzer", windows))]
fn main() {
    qexed_fuzz::fuzz_outbound_roundtrip(&[]);
}
