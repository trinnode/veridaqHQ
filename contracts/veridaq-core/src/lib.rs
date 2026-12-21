#![no_std]
// Contract entrypoints are part of the on-chain ABI. Folding their arguments
// into a struct would change every deployed client's call encoding, so the
// argument-count lint is not actionable here.
#![allow(clippy::too_many_arguments)]
use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, token, vec, Address, BytesN, Env, IntoVal,
    Symbol, Vec,
};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum CoreError {
    Unauthorized = 1,
    InstitutionNotActive = 2,
    CredentialNotFound = 3,
    CredentialRevoked = 4,
    AlreadyRevoked = 5,
    AlreadyRegistered = 6,
    EmptyBatch = 7,
    ArrayLengthMismatch = 8,
    InsufficientFee = 9,
    ProofVerificationFailed = 10,
    NotFound = 11,
    InvalidAmount = 12,
    InvalidClaim = 13,
    BatchTooLarge = 14,
    InvalidCredential = 15,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct CredentialRecord {
    pub commitment: BytesN<32>,
    pub nullifier: BytesN<32>,
    pub institution_id: BytesN<32>,
    pub graduation_year: u32,
    pub degree_type_code: u32,
    pub registered_at: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct Revocation {
    pub nullifier: BytesN<32>,
    pub institution_id: BytesN<32>,
    pub reason_code: u32,
    pub revoked_at: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct VerificationRequest {
    pub id: BytesN<32>,
    pub employer: Address,
    pub institution_id: BytesN<32>,
    pub nullifier: BytesN<32>,
    pub claim_type: u32,
    pub threshold: u64,
    pub verified: bool,
    pub timestamp: u64,
    pub fee_paid: i128,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct FeeConfig {
    pub verification_fee: i128,
    pub institution_share_bps: u32,
    pub admin_share_bps: u32,
    pub pool_share_bps: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct EmployerState {
    pub free_remaining: u32,
    pub total: u32,
}

#[derive(Clone)]
#[contracttype]
pub enum DataKey {
    Admin,
    InstReg,
    Groth16Verifier,
    VkHash,
    XlmAsset,
    FeeCfg,
    Record(BytesN<32>),
    Revoked(BytesN<32>),
    Employer(Address),
    Verification(BytesN<32>),
    InstBal(BytesN<32>),
    AdminBal,
    PoolBal,
    TotalCreds,
    TotalRevokes,
    TotalVerifs,
}

const FEE: i128 = 1_000_000;
const INST_BPS: u32 = 2000;
const ADMIN_BPS: u32 = 7000;
const POOL_BPS: u32 = 1000;
const BPS_DEN: u32 = 10000;
const FREE_COUNT: u32 = 3;
const TTL_THRESHOLD: u32 = 10_000;

fn bump_instance_ttl(env: &Env) {
    let max_ttl = env.storage().max_ttl();
    env.storage().instance().extend_ttl(TTL_THRESHOLD, max_ttl);
}

fn bump_persistent_ttl(env: &Env, key: &DataKey) {
    let max_ttl = env.storage().max_ttl();
    env.storage()
        .persistent()
        .extend_ttl(key, TTL_THRESHOLD, max_ttl);
}

fn make_id(env: &Env, n: u32) -> BytesN<32> {
    let mut b = [0u8; 32];
    b[..4].copy_from_slice(&n.to_be_bytes());
    BytesN::from_array(env, &b)
}

#[contract]
pub struct VeridaqCore;

#[contractimpl]
impl VeridaqCore {
    pub fn initialize(
        env: Env,
        admin: Address,
        institution_registry: Address,
        groth16_verifier: Address,
        verifier_vk_hash: BytesN<32>,
        xlm_asset: Address,
    ) {
        admin.require_auth();
        let existing_admin: Option<Address> = env.storage().instance().get(&DataKey::Admin);
        if let Some(existing_admin) = existing_admin {
            let existing_registry: Address = env
                .storage()
                .instance()
                .get(&DataKey::InstReg)
                .expect("missing registry on initialized core");
            let existing_verifier: Address = env
                .storage()
                .instance()
                .get(&DataKey::Groth16Verifier)
                .expect("missing verifier on initialized core");
            let existing_vk_hash: BytesN<32> = env
                .storage()
                .instance()
                .get(&DataKey::VkHash)
                .expect("missing verification key hash on initialized core");
            let existing_xlm: Address = env
                .storage()
                .instance()
                .get(&DataKey::XlmAsset)
                .expect("missing XLM asset on initialized core");
            if existing_admin != admin
                || existing_registry != institution_registry
                || existing_verifier != groth16_verifier
                || existing_vk_hash != verifier_vk_hash
                || existing_xlm != xlm_asset
            {
                panic!("core already initialized with different configuration");
            }
            bump_instance_ttl(&env);
            return;
        }
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage()
            .instance()
            .set(&DataKey::InstReg, &institution_registry);
        env.storage()
            .instance()
            .set(&DataKey::Groth16Verifier, &groth16_verifier);
        env.storage()
            .instance()
            .set(&DataKey::VkHash, &verifier_vk_hash);
        env.storage().instance().set(&DataKey::XlmAsset, &xlm_asset);
        env.storage().instance().set(&DataKey::AdminBal, &0i128);
        env.storage().instance().set(&DataKey::PoolBal, &0i128);
        env.storage().instance().set(&DataKey::TotalCreds, &0u32);
        env.storage().instance().set(&DataKey::TotalRevokes, &0u32);
        env.storage().instance().set(&DataKey::TotalVerifs, &0u32);
        env.storage().instance().set(
            &DataKey::FeeCfg,
            &FeeConfig {
                verification_fee: FEE,
                institution_share_bps: INST_BPS,
                admin_share_bps: ADMIN_BPS,
                pool_share_bps: POOL_BPS,
            },
        );
        bump_instance_ttl(&env);
    }

    // ── Credentials ──────────────────────────────────────────────────

    pub fn register_batch(
        env: Env,
        caller: Address,
        institution_id: BytesN<32>,
        commitments: Vec<BytesN<32>>,
        nullifiers: Vec<BytesN<32>>,
        graduation_years: Vec<u32>,
        degree_type_codes: Vec<u32>,
    ) -> Result<u32, CoreError> {
        bump_instance_ttl(&env);
        if commitments.is_empty() {
            return Err(CoreError::EmptyBatch);
        }
        if commitments.len() > 25 {
            return Err(CoreError::BatchTooLarge);
        }
        if commitments.len() != nullifiers.len()
            || commitments.len() != graduation_years.len()
            || commitments.len() != degree_type_codes.len()
        {
            return Err(CoreError::ArrayLengthMismatch);
        }
        caller.require_auth();

        let reg: Address = env
            .storage()
            .instance()
            .get(&DataKey::InstReg)
            .ok_or(CoreError::NotFound)?;
        let authorized: bool = env.invoke_contract(
            &reg,
            &Symbol::new(&env, "is_authorized_wallet"),
            (institution_id.clone(), caller.clone()).into_val(&env),
        );
        let platform_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(CoreError::Unauthorized)?;
        if !authorized && caller != platform_admin {
            return Err(CoreError::Unauthorized);
        }

        let active: bool = env.invoke_contract(
            &reg,
            &Symbol::new(&env, "is_active"),
            (institution_id.clone(),).into_val(&env),
        );
        if !active {
            return Err(CoreError::InstitutionNotActive);
        }

        let count = commitments.len();
        let mut newly_registered = 0u32;
        for i in 0..count {
            let n = nullifiers.get(i).unwrap();
            let c = commitments.get(i).unwrap();
            let graduation_year = graduation_years.get(i).unwrap();
            let degree_type_code = degree_type_codes.get(i).unwrap();

            if graduation_year < 1960 || graduation_year > 2030 {
                return Err(CoreError::InvalidCredential);
            }

            let record_key = DataKey::Record(n.clone());
            if let Some(existing) = env
                .storage()
                .persistent()
                .get::<_, CredentialRecord>(&record_key)
            {
                bump_persistent_ttl(&env, &record_key);
                if existing.commitment != c
                    || existing.institution_id != institution_id
                    || existing.graduation_year != graduation_year
                    || existing.degree_type_code != degree_type_code
                {
                    return Err(CoreError::AlreadyRegistered);
                }
                continue;
            }

            env.storage().persistent().set(
                &record_key,
                &CredentialRecord {
                    commitment: c,
                    nullifier: n.clone(),
                    institution_id: institution_id.clone(),
                    graduation_year,
                    degree_type_code,
                    registered_at: env.ledger().timestamp(),
                },
            );
            bump_persistent_ttl(&env, &record_key);
            newly_registered += 1;
        }

        let total: u32 = env
            .storage()
            .instance()
            .get(&DataKey::TotalCreds)
            .unwrap_or(0);
        env.storage()
            .instance()
            .set(&DataKey::TotalCreds, &(total + newly_registered));

        Ok(newly_registered)
    }

    pub fn get_record(env: Env, nullifier: BytesN<32>) -> Result<CredentialRecord, CoreError> {
        bump_instance_ttl(&env);
        let key = DataKey::Record(nullifier);
        let record = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(CoreError::CredentialNotFound)?;
        bump_persistent_ttl(&env, &key);
        Ok(record)
    }

    pub fn exists(env: Env, nullifier: BytesN<32>) -> bool {
        bump_instance_ttl(&env);
        let key = DataKey::Record(nullifier);
        let exists = env.storage().persistent().has(&key);
        if exists {
            bump_persistent_ttl(&env, &key);
        }
        exists
    }

    pub fn total_credentials(env: Env) -> u32 {
        bump_instance_ttl(&env);
        env.storage()
            .instance()
            .get(&DataKey::TotalCreds)
            .unwrap_or(0)
    }

    // ── Revocation ───────────────────────────────────────────────────

    pub fn revoke(
        env: Env,
        caller: Address,
        nullifier: BytesN<32>,
        rsn: u32,
    ) -> Result<(), CoreError> {
        bump_instance_ttl(&env);
        caller.require_auth();
        if env
            .storage()
            .persistent()
            .has(&DataKey::Revoked(nullifier.clone()))
        {
            return Err(CoreError::AlreadyRevoked);
        }
        let cred: CredentialRecord = env
            .storage()
            .persistent()
            .get(&DataKey::Record(nullifier.clone()))
            .ok_or(CoreError::CredentialNotFound)?;
        bump_persistent_ttl(&env, &DataKey::Record(nullifier.clone()));
        let reg: Address = env
            .storage()
            .instance()
            .get(&DataKey::InstReg)
            .ok_or(CoreError::NotFound)?;
        let authorized: bool = env.invoke_contract(
            &reg,
            &Symbol::new(&env, "is_authorized_wallet"),
            (cred.institution_id.clone(), caller.clone()).into_val(&env),
        );
        let platform_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(CoreError::Unauthorized)?;
        if !authorized && caller != platform_admin {
            return Err(CoreError::Unauthorized);
        }

        env.storage().persistent().set(
            &DataKey::Revoked(nullifier.clone()),
            &Revocation {
                nullifier: nullifier.clone(),
                institution_id: cred.institution_id,
                reason_code: rsn,
                revoked_at: env.ledger().timestamp(),
            },
        );
        bump_persistent_ttl(&env, &DataKey::Revoked(nullifier.clone()));
        let t: u32 = env
            .storage()
            .instance()
            .get(&DataKey::TotalRevokes)
            .unwrap_or(0);
        env.storage()
            .instance()
            .set(&DataKey::TotalRevokes, &(t + 1));
        Ok(())
    }

    pub fn is_revoked(env: Env, nullifier: BytesN<32>) -> bool {
        bump_instance_ttl(&env);
        let key = DataKey::Revoked(nullifier);
        let revoked = env.storage().persistent().has(&key);
        if revoked {
            bump_persistent_ttl(&env, &key);
        }
        revoked
    }

    pub fn total_revoked(env: Env) -> u32 {
        bump_instance_ttl(&env);
        env.storage()
            .instance()
            .get(&DataKey::TotalRevokes)
            .unwrap_or(0)
    }

    // ── Fees ─────────────────────────────────────────────────────────

    pub fn get_fee_config(env: Env) -> FeeConfig {
        bump_instance_ttl(&env);
        env.storage()
            .instance()
            .get(&DataKey::FeeCfg)
            .unwrap_or(FeeConfig {
                verification_fee: FEE,
                institution_share_bps: INST_BPS,
                admin_share_bps: ADMIN_BPS,
                pool_share_bps: POOL_BPS,
            })
    }

    pub fn set_fee(env: Env, caller: Address, fee: i128) -> Result<(), CoreError> {
        bump_instance_ttl(&env);
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(CoreError::Unauthorized)?;
        caller.require_auth();
        if caller != admin {
            return Err(CoreError::Unauthorized);
        }
        let mut c: FeeConfig = env
            .storage()
            .instance()
            .get(&DataKey::FeeCfg)
            .ok_or(CoreError::NotFound)?;
        if fee <= 0 || fee > i64::MAX as i128 {
            return Err(CoreError::InvalidAmount);
        }
        c.verification_fee = fee;
        env.storage().instance().set(&DataKey::FeeCfg, &c);
        Ok(())
    }

    pub fn get_inst_balance(env: Env, id: BytesN<32>) -> i128 {
        bump_instance_ttl(&env);
        let key = DataKey::InstBal(id);
        let balance = env.storage().persistent().get(&key).unwrap_or(0);
        if balance > 0 {
            bump_persistent_ttl(&env, &key);
        }
        balance
    }

    pub fn get_admin_balance(env: Env) -> i128 {
        bump_instance_ttl(&env);
        env.storage()
            .instance()
            .get(&DataKey::AdminBal)
            .unwrap_or(0)
    }

    pub fn get_pool_balance(env: Env) -> i128 {
        bump_instance_ttl(&env);
        env.storage().instance().get(&DataKey::PoolBal).unwrap_or(0)
    }

    pub fn withdraw_inst(
        env: Env,
        caller: Address,
        id: BytesN<32>,
        amt: i128,
    ) -> Result<(), CoreError> {
        bump_instance_ttl(&env);
        caller.require_auth();
        if amt <= 0 || amt > i64::MAX as i128 {
            return Err(CoreError::InvalidAmount);
        }
        let reg: Address = env
            .storage()
            .instance()
            .get(&DataKey::InstReg)
            .ok_or(CoreError::NotFound)?;
        let xlm: Address = env
            .storage()
            .instance()
            .get(&DataKey::XlmAsset)
            .ok_or(CoreError::NotFound)?;
        let authorized: bool = env.invoke_contract(
            &reg,
            &Symbol::new(&env, "is_authorized_wallet"),
            (id.clone(), caller.clone()).into_val(&env),
        );
        if !authorized {
            return Err(CoreError::Unauthorized);
        }

        let bal: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::InstBal(id.clone()))
            .unwrap_or(0);
        if amt > bal {
            return Err(CoreError::InsufficientFee);
        }
        let rem = bal - amt;
        if rem > 0 {
            env.storage()
                .persistent()
                .set(&DataKey::InstBal(id.clone()), &rem);
            bump_persistent_ttl(&env, &DataKey::InstBal(id));
        } else {
            env.storage().persistent().remove(&DataKey::InstBal(id));
        }

        let contract_address = env.current_contract_address();
        token::TokenClient::new(&env, &xlm).transfer(&contract_address, &caller, &amt);
        Ok(())
    }

    pub fn withdraw_admin(env: Env, caller: Address, amt: i128) -> Result<(), CoreError> {
        bump_instance_ttl(&env);
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(CoreError::Unauthorized)?;
        caller.require_auth();
        if caller != admin {
            return Err(CoreError::Unauthorized);
        }
        if amt <= 0 || amt > i64::MAX as i128 {
            return Err(CoreError::InvalidAmount);
        }
        let bal: i128 = env
            .storage()
            .instance()
            .get(&DataKey::AdminBal)
            .unwrap_or(0);
        if amt > bal {
            return Err(CoreError::InsufficientFee);
        }
        let xlm: Address = env
            .storage()
            .instance()
            .get(&DataKey::XlmAsset)
            .ok_or(CoreError::NotFound)?;
        env.storage()
            .instance()
            .set(&DataKey::AdminBal, &(bal - amt));

        let contract_address = env.current_contract_address();
        token::TokenClient::new(&env, &xlm).transfer(&contract_address, &caller, &amt);
        Ok(())
    }

    // ── Employer ─────────────────────────────────────────────────────

    pub fn init_employer(env: Env, caller: Address, emp: Address) -> Result<(), CoreError> {
        bump_instance_ttl(&env);
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(CoreError::Unauthorized)?;
        caller.require_auth();
        if caller != admin {
            return Err(CoreError::Unauthorized);
        }
        if !env
            .storage()
            .persistent()
            .has(&DataKey::Employer(emp.clone()))
        {
            env.storage().persistent().set(
                &DataKey::Employer(emp),
                &EmployerState {
                    free_remaining: FREE_COUNT,
                    total: 0,
                },
            );
        }
        Ok(())
    }

    pub fn get_employer(env: Env, emp: Address) -> Option<EmployerState> {
        bump_instance_ttl(&env);
        let key = DataKey::Employer(emp);
        let state = env.storage().persistent().get(&key);
        if state.is_some() {
            bump_persistent_ttl(&env, &key);
        }
        state
    }

    // ── Verification ─────────────────────────────────────────────────

    pub fn request_verification(
        env: Env,
        caller: Address,
        employer: Address,
        institution_id: BytesN<32>,
        nullifier: BytesN<32>,
        claim_type: u32,
        threshold: u64,
        proof_a: BytesN<64>,
        proof_b: BytesN<128>,
        proof_c: BytesN<64>,
        sig_commitment: BytesN<32>,
        sig_nullifier: BytesN<32>,
        sig_claim_type: BytesN<32>,
        sig_threshold: BytesN<32>,
    ) -> Result<bool, CoreError> {
        bump_instance_ttl(&env);
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(CoreError::Unauthorized)?;
        if caller == admin {
            caller.require_auth();
        } else if caller == employer {
            employer.require_auth();
        } else {
            return Err(CoreError::Unauthorized);
        }

        let reg: Address = env
            .storage()
            .instance()
            .get(&DataKey::InstReg)
            .ok_or(CoreError::NotFound)?;
        let active: bool = env.invoke_contract(
            &reg,
            &Symbol::new(&env, "is_active"),
            (institution_id.clone(),).into_val(&env),
        );
        if !active {
            return Err(CoreError::InstitutionNotActive);
        }

        let credential: CredentialRecord = env
            .storage()
            .persistent()
            .get(&DataKey::Record(nullifier.clone()))
            .ok_or(CoreError::CredentialNotFound)?;
        bump_persistent_ttl(&env, &DataKey::Record(nullifier.clone()));
        if credential.institution_id != institution_id {
            return Err(CoreError::CredentialNotFound);
        }
        // Claim 6 is manual-review only. The circuit supports claims 1-5;
        // threshold is meaningful only for the CGPA predicate (claim 5).
        if claim_type < 1
            || claim_type > 5
            || (claim_type == 5 && (threshold == 0 || threshold > 500))
            || (claim_type != 5 && threshold != 0)
        {
            return Err(CoreError::InvalidClaim);
        }
        let mut expected_claim = [0u8; 32];
        expected_claim[28..].copy_from_slice(&claim_type.to_be_bytes());
        let mut expected_threshold = [0u8; 32];
        expected_threshold[24..].copy_from_slice(&threshold.to_be_bytes());
        if credential.commitment != sig_commitment
            || credential.nullifier != sig_nullifier
            || BytesN::from_array(&env, &expected_claim) != sig_claim_type
            || BytesN::from_array(&env, &expected_threshold) != sig_threshold
        {
            return Err(CoreError::ProofVerificationFailed);
        }
        if env
            .storage()
            .persistent()
            .has(&DataKey::Revoked(nullifier.clone()))
        {
            return Err(CoreError::CredentialRevoked);
        }

        let xlm: Address = env
            .storage()
            .instance()
            .get(&DataKey::XlmAsset)
            .ok_or(CoreError::NotFound)?;
        let fee_paid: i128;
        let mut employer_state: EmployerState = env
            .storage()
            .persistent()
            .get(&DataKey::Employer(employer.clone()))
            .unwrap_or(EmployerState {
                free_remaining: FREE_COUNT,
                total: 0,
            });
        if employer_state.free_remaining > 0 {
            employer_state.free_remaining -= 1;
            employer_state.total += 1;
            env.storage()
                .persistent()
                .set(&DataKey::Employer(employer.clone()), &employer_state);
            bump_persistent_ttl(&env, &DataKey::Employer(employer.clone()));
            fee_paid = 0;
        } else {
            let cfg: FeeConfig = env
                .storage()
                .instance()
                .get(&DataKey::FeeCfg)
                .ok_or(CoreError::NotFound)?;
            if cfg.verification_fee <= 0 {
                return Err(CoreError::InvalidAmount);
            }
            fee_paid = cfg.verification_fee;
            token::TokenClient::new(&env, &xlm).transfer(
                &caller,
                env.current_contract_address(),
                &fee_paid,
            );
            employer_state.total += 1;
            env.storage()
                .persistent()
                .set(&DataKey::Employer(employer.clone()), &employer_state);
            bump_persistent_ttl(&env, &DataKey::Employer(employer.clone()));
            Self::distribute(&env, &institution_id, fee_paid)?;
        }

        let verifier: Address = env
            .storage()
            .instance()
            .get(&DataKey::Groth16Verifier)
            .ok_or(CoreError::NotFound)?;
        let vk_hash: BytesN<32> = env
            .storage()
            .instance()
            .get(&DataKey::VkHash)
            .ok_or(CoreError::NotFound)?;

        let mut pv = vec![&env];
        pv.push_back(sig_commitment);
        pv.push_back(sig_nullifier);
        pv.push_back(sig_claim_type);
        pv.push_back(sig_threshold);

        let is_valid = env.invoke_contract::<bool>(
            &verifier,
            &Symbol::new(&env, "verify_raw"),
            (vk_hash, proof_a, proof_b, proof_c, pv).into_val(&env),
        );

        let t: u32 = env
            .storage()
            .instance()
            .get(&DataKey::TotalVerifs)
            .unwrap_or(0);
        let rid = make_id(&env, t + 1);
        env.storage().persistent().set(
            &DataKey::Verification(rid.clone()),
            &VerificationRequest {
                id: rid.clone(),
                employer,
                institution_id,
                nullifier,
                claim_type,
                threshold,
                verified: is_valid,
                timestamp: env.ledger().timestamp(),
                fee_paid,
            },
        );
        bump_persistent_ttl(&env, &DataKey::Verification(rid.clone()));
        env.storage()
            .instance()
            .set(&DataKey::TotalVerifs, &(t + 1));

        Ok(is_valid)
    }

    pub fn get_verification(env: Env, id: BytesN<32>) -> Result<VerificationRequest, CoreError> {
        bump_instance_ttl(&env);
        let key = DataKey::Verification(id);
        let request = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(CoreError::NotFound)?;
        bump_persistent_ttl(&env, &key);
        Ok(request)
    }

    pub fn extend_instance_ttl(env: Env) {
        bump_instance_ttl(&env);
    }

    pub fn extend_credential_ttls(env: Env, nullifiers: Vec<BytesN<32>>) -> Result<u32, CoreError> {
        bump_instance_ttl(&env);
        if nullifiers.len() > 25 {
            return Err(CoreError::BatchTooLarge);
        }
        let mut extended = 0u32;
        for nullifier in nullifiers.iter() {
            let record_key = DataKey::Record(nullifier.clone());
            if env.storage().persistent().has(&record_key) {
                bump_persistent_ttl(&env, &record_key);
                extended += 1;
            }
            let revoked_key = DataKey::Revoked(nullifier);
            if env.storage().persistent().has(&revoked_key) {
                bump_persistent_ttl(&env, &revoked_key);
                extended += 1;
            }
        }
        Ok(extended)
    }

    pub fn extend_employer_ttls(env: Env, employers: Vec<Address>) -> Result<u32, CoreError> {
        bump_instance_ttl(&env);
        if employers.len() > 25 {
            return Err(CoreError::BatchTooLarge);
        }
        let mut extended = 0u32;
        for employer in employers.iter() {
            let key = DataKey::Employer(employer);
            if env.storage().persistent().has(&key) {
                bump_persistent_ttl(&env, &key);
                extended += 1;
            }
        }
        Ok(extended)
    }

    pub fn extend_inst_balance_ttls(
        env: Env,
        institution_ids: Vec<BytesN<32>>,
    ) -> Result<u32, CoreError> {
        bump_instance_ttl(&env);
        if institution_ids.len() > 25 {
            return Err(CoreError::BatchTooLarge);
        }
        let mut extended = 0u32;
        for institution_id in institution_ids.iter() {
            let key = DataKey::InstBal(institution_id);
            if env.storage().persistent().has(&key) {
                bump_persistent_ttl(&env, &key);
                extended += 1;
            }
        }
        Ok(extended)
    }

    pub fn total_verifications(env: Env) -> u32 {
        bump_instance_ttl(&env);
        env.storage()
            .instance()
            .get(&DataKey::TotalVerifs)
            .unwrap_or(0)
    }

    fn distribute(env: &Env, inst_id: &BytesN<32>, amount: i128) -> Result<(), CoreError> {
        let cfg: FeeConfig = env
            .storage()
            .instance()
            .get(&DataKey::FeeCfg)
            .ok_or(CoreError::NotFound)?;
        let is = amount * (cfg.institution_share_bps as i128) / (BPS_DEN as i128);
        let as_ = amount * (cfg.admin_share_bps as i128) / (BPS_DEN as i128);
        let ps = amount * (cfg.pool_share_bps as i128) / (BPS_DEN as i128);

        let ib: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::InstBal(inst_id.clone()))
            .unwrap_or(0);
        env.storage()
            .persistent()
            .set(&DataKey::InstBal(inst_id.clone()), &(ib + is));
        bump_persistent_ttl(env, &DataKey::InstBal(inst_id.clone()));

        let ab: i128 = env
            .storage()
            .instance()
            .get(&DataKey::AdminBal)
            .unwrap_or(0);
        env.storage()
            .instance()
            .set(&DataKey::AdminBal, &(ab + as_));

        let pb: i128 = env.storage().instance().get(&DataKey::PoolBal).unwrap_or(0);
        env.storage().instance().set(&DataKey::PoolBal, &(pb + ps));

        Ok(())
    }
}

mod test;
