#![no_main]
// libFuzzer 目标：`cargo +nightly fuzz run fuzz_translate -F libfuzzer -- -rss_limit_mb=2048`
#[cfg(feature = "libfuzzer")]
libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    qexed_fuzz::fuzz_translate(data);
});
