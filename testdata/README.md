# Test data

`m0_record.wasm` and `m0_factory.wasm` are the two upgradeable contracts as built at M0. They are test fixtures, not build output. The upgrade tests in `contracts/*/src/test.rs` load them with `include_bytes!` and use them as the code to upgrade to. The tests check that `propose_upgrade` and `execute_upgrade` replace the running contract only after the delay, and that the new code still reads the stored state.

Keep these files as they are. A rebuilt contract would differ from them, and the tests only need some other valid contract to upgrade to.
