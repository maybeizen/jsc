use std::panic::panic_any;

use njc_runtime_abi::{COMPLETION_THROW, RuntimeInitFn};

use super::*;

#[test]
fn initialization_checks_the_caller_abi_version() {
    let initialize: RuntimeInitFn = njc_rt_init;
    assert_eq!(initialize(RUNTIME_ABI_VERSION), COMPLETION_NORMAL);
    assert_eq!(
        initialize(RUNTIME_ABI_VERSION + 1),
        COMPLETION_FATAL_INTERNAL
    );
    assert_eq!(initialize(0), COMPLETION_FATAL_INTERNAL);
}

#[test]
fn panic_boundary_preserves_returned_status() {
    assert_eq!(catch_runtime_panic(|| COMPLETION_THROW), COMPLETION_THROW);
}

#[test]
fn panic_boundary_returns_fatal_status_without_dropping_payload() {
    struct PanicOnDrop;

    impl Drop for PanicOnDrop {
        fn drop(&mut self) {
            panic!("the runtime must not drop a caught panic payload");
        }
    }

    assert_eq!(
        catch_runtime_panic(|| panic_any(PanicOnDrop)),
        COMPLETION_FATAL_INTERNAL
    );
}
