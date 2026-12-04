extern crate std;

use super::*;
use soroban_sdk::{testutils::Address as _, BytesN, Env};

#[test]
fn constructor_stores_admin_circle_wasm_and_record() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let record = Address::generate(&env);
    let circle_wasm = BytesN::from_array(&env, &[7; 32]);

    let id = env.register(
        CircleFactory,
        (admin.clone(), circle_wasm.clone(), record.clone()),
    );
    let factory = CircleFactoryClient::new(&env, &id);

    assert_eq!(factory.admin(), admin);
    assert_eq!(factory.circle_wasm(), circle_wasm);
    assert_eq!(factory.record(), record);
    assert_eq!(factory.circle_count(), 0);
}
