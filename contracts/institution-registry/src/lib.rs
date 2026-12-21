#![no_std]
use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, vec, Address, BytesN, Env, String, Vec,
};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum InstitutionError {
    AlreadyRegistered = 1,
    NotFound = 2,
    NotActive = 3,
    Unauthorized = 4,
    BatchTooLarge = 5,
    InvalidAmount = 6,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[contracttype]
pub struct Institution {
    pub id: BytesN<32>,
    pub name: String,
    pub admin: Address,
    pub active: bool,
    pub registered_at: u64,
    pub total_earned: i128,
    pub wallet: Address,
}

#[derive(Clone)]
#[contracttype]
pub enum DataKey {
    Admin,
    Institution(BytesN<32>),
    InstitutionIds,
    InstitutionCount,
}

#[contract]
pub struct InstitutionRegistry;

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

#[contractimpl]
impl InstitutionRegistry {
    pub fn initialize(env: Env, admin: Address) {
        admin.require_auth();
        let existing: Option<Address> = env.storage().instance().get(&DataKey::Admin);
        if let Some(existing_admin) = existing {
            if existing_admin != admin {
                panic!("registry already initialized with a different admin");
            }
            bump_instance_ttl(&env);
            return;
        }
        env.storage().instance().set(&DataKey::Admin, &admin);
        bump_instance_ttl(&env);
    }

    pub fn register(
        env: Env,
        caller: Address,
        id: BytesN<32>,
        name: String,
        admin_wallet: Address,
    ) -> Result<(), InstitutionError> {
        bump_instance_ttl(&env);
        let platform_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(InstitutionError::Unauthorized)?;

        caller.require_auth();
        if caller != platform_admin {
            return Err(InstitutionError::Unauthorized);
        }

        let institution_key = DataKey::Institution(id.clone());
        if let Some(existing) = env
            .storage()
            .persistent()
            .get::<_, Institution>(&institution_key)
        {
            bump_persistent_ttl(&env, &institution_key);
            if existing.name == name
                && existing.admin == admin_wallet
                && existing.wallet == admin_wallet
            {
                return Ok(());
            }
            return Err(InstitutionError::AlreadyRegistered);
        }

        let inst = Institution {
            id: id.clone(),
            name,
            admin: admin_wallet.clone(),
            active: true,
            registered_at: env.ledger().timestamp(),
            total_earned: 0,
            wallet: admin_wallet,
        };

        env.storage()
            .persistent()
            .set(&DataKey::Institution(id.clone()), &inst);
        bump_persistent_ttl(&env, &DataKey::Institution(id.clone()));

        let mut ids: Vec<BytesN<32>> = env
            .storage()
            .instance()
            .get(&DataKey::InstitutionIds)
            .unwrap_or(vec![&env]);

        ids.push_back(id.clone());
        env.storage().instance().set(&DataKey::InstitutionIds, &ids);
        bump_instance_ttl(&env);

        let count: u32 = env
            .storage()
            .instance()
            .get(&DataKey::InstitutionCount)
            .unwrap_or(0);
        env.storage()
            .instance()
            .set(&DataKey::InstitutionCount, &(count + 1));
        bump_instance_ttl(&env);

        Ok(())
    }

    pub fn deactivate(env: Env, caller: Address, id: BytesN<32>) -> Result<(), InstitutionError> {
        bump_instance_ttl(&env);
        let platform_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(InstitutionError::Unauthorized)?;

        caller.require_auth();
        if caller != platform_admin {
            return Err(InstitutionError::Unauthorized);
        }

        let mut inst: Institution = env
            .storage()
            .persistent()
            .get(&DataKey::Institution(id.clone()))
            .ok_or(InstitutionError::NotFound)?;

        bump_persistent_ttl(&env, &DataKey::Institution(id.clone()));
        inst.active = false;
        env.storage()
            .persistent()
            .set(&DataKey::Institution(id.clone()), &inst);
        bump_persistent_ttl(&env, &DataKey::Institution(id));
        Ok(())
    }

    pub fn reactivate(env: Env, caller: Address, id: BytesN<32>) -> Result<(), InstitutionError> {
        bump_instance_ttl(&env);
        let platform_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(InstitutionError::Unauthorized)?;

        caller.require_auth();
        if caller != platform_admin {
            return Err(InstitutionError::Unauthorized);
        }

        let mut inst: Institution = env
            .storage()
            .persistent()
            .get(&DataKey::Institution(id.clone()))
            .ok_or(InstitutionError::NotFound)?;

        bump_persistent_ttl(&env, &DataKey::Institution(id.clone()));
        inst.active = true;
        env.storage()
            .persistent()
            .set(&DataKey::Institution(id.clone()), &inst);
        bump_persistent_ttl(&env, &DataKey::Institution(id));
        Ok(())
    }

    pub fn update_wallet(
        env: Env,
        caller: Address,
        id: BytesN<32>,
        new_wallet: Address,
    ) -> Result<(), InstitutionError> {
        bump_instance_ttl(&env);
        let mut inst: Institution = env
            .storage()
            .persistent()
            .get(&DataKey::Institution(id.clone()))
            .ok_or(InstitutionError::NotFound)?;
        caller.require_auth();
        if caller != inst.admin {
            return Err(InstitutionError::Unauthorized);
        }
        bump_persistent_ttl(&env, &DataKey::Institution(id.clone()));
        inst.admin = new_wallet.clone();
        inst.wallet = new_wallet;
        env.storage()
            .persistent()
            .set(&DataKey::Institution(id.clone()), &inst);
        bump_persistent_ttl(&env, &DataKey::Institution(id));
        Ok(())
    }

    pub fn add_earnings(
        env: Env,
        caller: Address,
        id: BytesN<32>,
        amount: i128,
    ) -> Result<(), InstitutionError> {
        bump_instance_ttl(&env);
        caller.require_auth();
        let platform_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(InstitutionError::Unauthorized)?;
        if caller != platform_admin {
            return Err(InstitutionError::Unauthorized);
        }
        if amount <= 0 || amount > i64::MAX as i128 {
            return Err(InstitutionError::InvalidAmount);
        }
        let mut inst: Institution = env
            .storage()
            .persistent()
            .get(&DataKey::Institution(id.clone()))
            .ok_or(InstitutionError::NotFound)?;
        bump_persistent_ttl(&env, &DataKey::Institution(id.clone()));
        if inst.total_earned > i128::MAX - amount {
            return Err(InstitutionError::InvalidAmount);
        }
        inst.total_earned += amount;
        env.storage()
            .persistent()
            .set(&DataKey::Institution(id.clone()), &inst);
        bump_persistent_ttl(&env, &DataKey::Institution(id));
        Ok(())
    }

    pub fn is_authorized_wallet(env: Env, id: BytesN<32>, wallet: Address) -> bool {
        bump_instance_ttl(&env);
        let key = DataKey::Institution(id);
        let institution = env.storage().persistent().get::<_, Institution>(&key);
        if institution.is_some() {
            bump_persistent_ttl(&env, &key);
        }
        institution
            .map(|institution| institution.active && institution.admin == wallet)
            .unwrap_or(false)
    }

    pub fn is_active(env: Env, id: BytesN<32>) -> bool {
        bump_instance_ttl(&env);
        let key = DataKey::Institution(id);
        let institution = env.storage().persistent().get::<_, Institution>(&key);
        if institution.is_some() {
            bump_persistent_ttl(&env, &key);
        }
        institution
            .map(|institution| institution.active)
            .unwrap_or(false)
    }

    pub fn get_institution(env: Env, id: BytesN<32>) -> Result<Institution, InstitutionError> {
        bump_instance_ttl(&env);
        let key = DataKey::Institution(id);
        let institution = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(InstitutionError::NotFound)?;
        bump_persistent_ttl(&env, &key);
        Ok(institution)
    }

    pub fn get_admin(env: Env) -> Result<Address, InstitutionError> {
        bump_instance_ttl(&env);
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(InstitutionError::NotFound)
    }

    pub fn get_all_ids(env: Env) -> Vec<BytesN<32>> {
        bump_instance_ttl(&env);
        env.storage()
            .instance()
            .get(&DataKey::InstitutionIds)
            .unwrap_or(vec![&env])
    }

    pub fn extend_instance_ttl(env: Env) {
        bump_instance_ttl(&env);
    }

    pub fn extend_institution_ttls(
        env: Env,
        institution_ids: Vec<BytesN<32>>,
    ) -> Result<u32, InstitutionError> {
        bump_instance_ttl(&env);
        if institution_ids.len() > 25 {
            return Err(InstitutionError::BatchTooLarge);
        }
        let mut extended = 0u32;
        for institution_id in institution_ids.iter() {
            let key = DataKey::Institution(institution_id);
            if env.storage().persistent().has(&key) {
                bump_persistent_ttl(&env, &key);
                extended += 1;
            }
        }
        Ok(extended)
    }

    pub fn count(env: Env) -> u32 {
        bump_instance_ttl(&env);
        env.storage()
            .instance()
            .get(&DataKey::InstitutionCount)
            .unwrap_or(0)
    }
}

mod test;
