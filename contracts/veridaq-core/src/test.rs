#![cfg(test)]
use crate::{CoreError, VeridaqCore, VeridaqCoreClient};
use soroban_sdk::{
    crypto::bn254::{Bn254G1Affine, Bn254G2Affine},
    testutils::Address as _,
    vec, Address, BytesN, Env, String,
};

fn setup() -> (
    Env,
    VeridaqCoreClient<'static>,
    Address,
    BytesN<32>,
    Address,
) {
    let env = Env::default();

    let admin = Address::generate(&env);
    let inst_wallet = admin.clone();
    let inst_id_bytes = BytesN::from_array(&env, &[1u8; 32]);

    env.mock_all_auths();

    // Register native XLM asset
    let xlm_asset = env
        .register_stellar_asset_contract_v2(admin.clone())
        .address();

    // Deploy institution registry
    let inst_id = env.register(institution_registry::InstitutionRegistry, ());
    let inst_client = institution_registry::InstitutionRegistryClient::new(&env, &inst_id);
    inst_client.initialize(&admin);
    inst_client.register(
        &admin,
        &inst_id_bytes,
        &String::from_str(&env, "Test Uni"),
        &inst_wallet,
    );

    // Deploy groth16 verifier
    let v_id = env.register(groth16_verifier::Groth16Verifier, ());
    let v_client = groth16_verifier::Groth16VerifierClient::new(&env, &v_id);
    v_client.initialize(&admin);

    let vk_hash = BytesN::from_array(&env, &[2u8; 32]);
    let zero_g1 = Bn254G1Affine::from_bytes(BytesN::from_array(&env, &[0u8; 64]));
    let zero_g2 = Bn254G2Affine::from_bytes(BytesN::from_array(&env, &[0u8; 128]));
    let mut ic = vec![&env];
    ic.push_back(zero_g1.clone());
    ic.push_back(zero_g1.clone());
    ic.push_back(zero_g1.clone());
    ic.push_back(zero_g1.clone());
    ic.push_back(zero_g1.clone());
    let vk = groth16_verifier::VerificationKey {
        alpha: zero_g1.clone(),
        beta: zero_g2.clone(),
        gamma: zero_g2.clone(),
        delta: zero_g2.clone(),
        ic,
    };
    v_client.register_vk(&admin, &vk_hash, &vk);

    // Deploy veridaq core
    let core_id = env.register(VeridaqCore, ());
    let core = VeridaqCoreClient::new(&env, &core_id);
    core.initialize(&admin, &inst_id, &v_id, &vk_hash, &xlm_asset);

    (env, core, admin, inst_id_bytes, xlm_asset)
}

#[test]
fn test_initialize() {
    let (_env, core, _admin, _inst_id, _xlm) = setup();
    let fee = core.get_fee_config();
    assert_eq!(fee.verification_fee, 1_000_000);
    assert_eq!(core.total_credentials(), 0);
    assert_eq!(core.total_verifications(), 0);
}

#[test]
fn test_register_batch() {
    let (env, core, admin, inst_id, _xlm) = setup();
    let c = BytesN::from_array(&env, &[10u8; 32]);
    let n = BytesN::from_array(&env, &[20u8; 32]);

    let count = core.register_batch(
        &admin,
        &inst_id,
        &vec![&env, c],
        &vec![&env, n],
        &vec![&env, 2025u32],
        &vec![&env, 1u32],
    );
    assert_eq!(count, 1);
    assert!(core.exists(&BytesN::from_array(&env, &[20u8; 32])));
    assert_eq!(core.total_credentials(), 1);
}

#[test]
fn test_register_batch_is_idempotent_for_identical_records() {
    let (env, core, admin, inst_id, _xlm) = setup();
    let commitment = BytesN::from_array(&env, &[31u8; 32]);
    let nullifier = BytesN::from_array(&env, &[41u8; 32]);
    let commitments = vec![&env, commitment];
    let nullifiers = vec![&env, nullifier];
    let years = vec![&env, 2025u32];
    let degree_types = vec![&env, 1u32];

    let first = core.register_batch(
        &admin,
        &inst_id,
        &commitments,
        &nullifiers,
        &years,
        &degree_types,
    );
    let retry = core.register_batch(
        &admin,
        &inst_id,
        &commitments,
        &nullifiers,
        &years,
        &degree_types,
    );

    assert_eq!(first, 1);
    assert_eq!(retry, 0);
    assert_eq!(core.total_credentials(), 1);
}

#[test]
fn test_verification_rejects_mismatched_credential_commitment() {
    let (env, core, admin, inst_id, _xlm) = setup();
    let commitment = BytesN::from_array(&env, &[10u8; 32]);
    let nullifier = BytesN::from_array(&env, &[20u8; 32]);
    core.register_batch(
        &admin,
        &inst_id,
        &vec![&env, commitment],
        &vec![&env, nullifier.clone()],
        &vec![&env, 2025u32],
        &vec![&env, 1u32],
    );

    let mut claim = [0u8; 32];
    claim[28..].copy_from_slice(&5u32.to_be_bytes());
    let mut threshold = [0u8; 32];
    threshold[24..].copy_from_slice(&350u64.to_be_bytes());
    let employer = Address::generate(&env);
    let wrong_commitment = BytesN::from_array(&env, &[99u8; 32]);
    let proof_a = BytesN::from_array(&env, &[0u8; 64]);
    let proof_b = BytesN::from_array(&env, &[0u8; 128]);
    let proof_c = BytesN::from_array(&env, &[0u8; 64]);

    let result = core.try_request_verification(
        &admin,
        &employer,
        &inst_id,
        &nullifier,
        &5u32,
        &350u64,
        &proof_a,
        &proof_b,
        &proof_c,
        &wrong_commitment,
        &nullifier,
        &BytesN::from_array(&env, &claim),
        &BytesN::from_array(&env, &threshold),
    );
    assert_eq!(
        result.err().unwrap().unwrap(),
        CoreError::ProofVerificationFailed
    );
}

#[test]
fn test_automatic_verification_rejects_manual_claim_six() {
    let (env, core, admin, inst_id, _xlm) = setup();
    let commitment = BytesN::from_array(&env, &[10u8; 32]);
    let nullifier = BytesN::from_array(&env, &[20u8; 32]);
    core.register_batch(
        &admin,
        &inst_id,
        &vec![&env, commitment.clone()],
        &vec![&env, nullifier.clone()],
        &vec![&env, 2025u32],
        &vec![&env, 1u32],
    );

    let mut claim = [0u8; 32];
    claim[28..].copy_from_slice(&6u32.to_be_bytes());
    let threshold = [0u8; 32];
    let employer = Address::generate(&env);
    let proof_a = BytesN::from_array(&env, &[0u8; 64]);
    let proof_b = BytesN::from_array(&env, &[0u8; 128]);
    let proof_c = BytesN::from_array(&env, &[0u8; 64]);

    let result = core.try_request_verification(
        &admin,
        &employer,
        &inst_id,
        &nullifier,
        &6u32,
        &0u64,
        &proof_a,
        &proof_b,
        &proof_c,
        &commitment,
        &nullifier,
        &BytesN::from_array(&env, &claim),
        &BytesN::from_array(&env, &threshold),
    );
    assert_eq!(result.err().unwrap().unwrap(), CoreError::InvalidClaim);
}

#[test]
fn test_withdrawals_reject_zero_or_negative_amounts() {
    let (env, core, admin, inst_id, _xlm) = setup();
    let zero = core.try_withdraw_inst(&admin, &inst_id, &0i128);
    assert_eq!(zero.err().unwrap().unwrap(), CoreError::InvalidAmount);
    let negative = core.try_withdraw_admin(&admin, &(-1i128));
    assert_eq!(
        negative.err().unwrap().unwrap(),
        CoreError::InvalidAmount
    );
}

#[test]
fn test_non_institution_wallet_cannot_register_batch() {
    let (env, core, _admin, inst_id, _xlm) = setup();
    let imposter = Address::generate(&env);
    let commitment = BytesN::from_array(&env, &[11u8; 32]);
    let nullifier = BytesN::from_array(&env, &[21u8; 32]);

    let result = core.try_register_batch(
        &imposter,
        &inst_id,
        &vec![&env, commitment],
        &vec![&env, nullifier],
        &vec![&env, 2025u32],
        &vec![&env, 1u32],
    );
    assert_eq!(result.err().unwrap().unwrap(), CoreError::Unauthorized);
}

#[test]
fn test_register_and_revoke() {
    let (env, core, admin, inst_id, _xlm) = setup();
    let c = BytesN::from_array(&env, &[10u8; 32]);
    let n = BytesN::from_array(&env, &[20u8; 32]);

    core.register_batch(
        &admin,
        &inst_id,
        &vec![&env, c],
        &vec![&env, n.clone()],
        &vec![&env, 2025u32],
        &vec![&env, 1u32],
    );
    assert!(!core.is_revoked(&n));
    core.revoke(&admin, &n, &3u32);
    assert!(core.is_revoked(&n));
}

#[test]
fn test_employer_initialization() {
    let (env, core, admin, _inst_id, _xlm) = setup();
    let employer = Address::generate(&env);

    core.init_employer(&admin, &employer);

    let state = core.get_employer(&employer).unwrap();
    assert_eq!(state.free_remaining, 3);
}

#[test]
fn test_fee_config() {
    let (_env, core, _admin, _inst_id, _xlm) = setup();
    let fee = core.get_fee_config();
    assert_eq!(fee.institution_share_bps, 2000);
    assert_eq!(fee.admin_share_bps, 7000);
    assert_eq!(fee.pool_share_bps, 1000);
}

#[test]
fn test_balances() {
    let (_env, core, _admin, inst_id, _xlm) = setup();
    assert_eq!(core.get_inst_balance(&inst_id), 0);
    assert_eq!(core.get_admin_balance(), 0);
    assert_eq!(core.get_pool_balance(), 0);
}

#[test]
fn test_revoke_reverts_not_found() {
    let (env, core, admin, _inst_id, _xlm) = setup();
    let n = BytesN::from_array(&env, &[99u8; 32]);
    let result = core.try_revoke(&admin, &n, &1u32);
    assert_eq!(
        result.err().unwrap().unwrap(),
        CoreError::CredentialNotFound
    );
}

#[test]
fn test_register_batch_reverts_empty() {
    let (env, core, admin, inst_id, _xlm) = setup();
    let empty_bytes = vec![&env];
    let empty_numbers = vec![&env];
    let result = core.try_register_batch(
        &admin,
        &inst_id,
        &empty_bytes,
        &empty_bytes,
        &empty_numbers,
        &empty_numbers,
    );
    assert_eq!(result.err().unwrap().unwrap(), CoreError::EmptyBatch);
}

#[test]
fn test_get_record() {
    let (env, core, admin, inst_id, _xlm) = setup();
    let c = BytesN::from_array(&env, &[42u8; 32]);
    let n = BytesN::from_array(&env, &[24u8; 32]);

    core.register_batch(
        &admin,
        &inst_id,
        &vec![&env, c.clone()],
        &vec![&env, n.clone()],
        &vec![&env, 2024u32],
        &vec![&env, 2u32],
    );

    let record = core.get_record(&n);
    assert_eq!(record.commitment, c);
    assert_eq!(record.graduation_year, 2024);
    assert_eq!(record.degree_type_code, 2);
}
