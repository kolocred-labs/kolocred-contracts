extern crate std;

use super::*;
use soroban_sdk::{testutils::Address as _, Env};

#[test]
fn constructor_stores_the_admin_and_leaves_the_factory_unset() {
    let env = Env::default();
    let admin = Address::generate(&env);

    let id = env.register(SavingsRecord, (admin.clone(),));
    let record = SavingsRecordClient::new(&env, &id);

    assert_eq!(record.admin(), admin);
    assert_eq!(record.factory(), None);
}
