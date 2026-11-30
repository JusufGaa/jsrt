#[macro_export]
macro_rules! init {
    () => {
        #[cfg(not(any(target_os = "macos", target_os = "ios", all(target_os = "windows", target_env = "gnu"), feature = "quickjs")))]
        {
            let platform = v8::new_default_platform(0, false).make_shared();
            v8::V8::initialize_platform(platform.clone());
            v8::V8::initialize();
        }
    }
}

#[macro_export]
macro_rules! worker {
    () => {{
        #[cfg(not(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "android",
            all(target_os = "windows", target_env = "gnu"),
            feature = "quickjs"
        )))]
        {
            $crate::worker::v8_worker::V8Worker::new()
        }
        // Only when the `quickjs` feature is enabled and `rquickjs` is
        // available does the QuickJS worker get compiled.
        #[cfg(all(feature = "quickjs", not(any(target_os = "macos", target_os = "ios"))))]
        {
            $crate::worker::quickjs_worker::QuickJsWorker::new()
        }
    }};
}
