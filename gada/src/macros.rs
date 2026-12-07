#[macro_export]
macro_rules! init {
    () => {
        #[cfg(all(
            feature = "v8",
            not(any(
                target_os = "macos",
                target_os = "ios",
                all(target_os = "windows", target_env = "gnu"),
                feature = "quickjs"
            ))
        ))]
        {
            // Expanded in the caller's crate: go through `$crate` so the
            // caller does not need its own `v8` dependency.
            $crate::worker::v8_worker::initialize();
        }
    }
}

#[macro_export]
macro_rules! worker {
    () => {{
        #[cfg(all(
            feature = "v8",
            not(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "android",
                all(target_os = "windows", target_env = "gnu"),
                feature = "quickjs"
            ))
        ))]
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
