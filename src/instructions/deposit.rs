//! Deposit instruction: parse and validate accounts, then (in process) move lamports into the vault.
//!
//! Uses Pinocchio's AccountView (account info), Address (32-byte pubkey), and ProgramError for validation.

use pinocchio::{AccountView, Address, error::ProgramError, ProgramResult};
use pinocchio_system::instructions::Transfer;

/// Accounts required for the Deposit instruction.
///
/// Holds references to the two accounts we care about: **owner** (the user's wallet)
/// and **vault** (the PDA that will hold the deposited lamports). The lifetime `'a`
/// ties this struct to the slice of accounts so we don't outlive the account data.
pub struct DepositAccounts<'a> {
    pub owner: &'a AccountView,
    pub vault: &'a AccountView,
}

/// Parse the account list into a validated `DepositAccounts` or return a `ProgramError`.
///
/// `TryFrom` is the standard way to "parse and validate" in one step. The runtime
/// passes a slice of accounts; we expect exactly three (owner, vault, and a third
/// e.g. system program) and validate each constraint before returning the struct.
impl<'a> TryFrom<&'a [AccountView]> for DepositAccounts<'a> {
    type Error = ProgramError;

    fn try_from(accounts: &'a [AccountView]) -> Result<Self, Self::Error> {
        // Expect exactly three accounts: owner, vault, and one more (e.g. system program).
        // If the slice doesn't have exactly three elements, return NotEnoughAccountKeys.
        let [owner, vault, _] = accounts else {
            return Err(ProgramError::NotEnoughAccountKeys);
        };

        // 1. Owner must have signed the transaction (they are depositing from their wallet).
        //    Otherwise someone could try to use another user's wallet as "owner" for the PDA.
        if !owner.is_signer() {
            return Err(ProgramError::InvalidAccountOwner);
        }

        // 2. Vault must be owned by the System Program (pinocchio_system::ID).
        //    That means it's an uninitialized account we're allowed to create/assign;
        //    we're about to create it and assign it to our program.
        if !vault.owned_by(&pinocchio_system::ID) {
            return Err(ProgramError::InvalidAccountOwner);
        }

        // 3. Vault must be uninitialized: 0 lamports = not yet created.
        //    If it already had lamports, we'd be overwriting an existing account.
        if vault.lamports() != 0 {
            return Err(ProgramError::InvalidAccountData);
        }

        // 4. Vault must be the PDA derived from seeds ["vault", owner.address()] and our program ID.
        //    That gives one canonical vault per (owner, program). Clients must pass that PDA;
        //    we reject any other "vault" account. find_program_address(seeds, program_id)
        //    returns (address, bump); we only need to compare vault.address() to the derived address.
        let (vault_key, _) = Address::find_program_address(
            &[b"vault", owner.address().as_ref()],
            &crate::ID,
        );
        if vault.address() != &vault_key {
            return Err(ProgramError::InvalidAccountOwner);
        }

        Ok(Self { owner, vault })
    }
}


pub struct DepositInstructionData {
    pub amount: u64,
}

impl<'a> TryFrom<&'a [u8]> for DepositInstructionData {
    type Error = ProgramError;

    fn try_from(data: &'a [u8]) -> Result<Self, Self::Error> {
        if data.len() != size_of::<u64>() {
            return Err(ProgramError::InvalidInstructionData);
        }

        let amount = u64::from_le_bytes(data.try_into().unwrap());

        if amount == 0 {
            return Err(ProgramError::InvalidInstructionData);
        }

        Ok(Self { amount })
    }
}

/// Deposit instruction: parse and validate accounts, then (in process) move lamports into the vault.
///
/// Uses Pinocchio's AccountView (account info), Address (32-byte pubkey), and ProgramError for validation.
pub struct Deposit<'a> {
    pub accounts: DepositAccounts<'a>,
    pub instruction_data: DepositInstructionData,
}

impl<'a> TryFrom<(&'a [u8], &'a [AccountView])> for Deposit<'a> {
    type Error = ProgramError;

    fn try_from((data, accounts): (&'a [u8], &'a [AccountView])) -> Result<Self, Self::Error> {
        let accounts = DepositAccounts::try_from(accounts)?;
        let instruction_data = DepositInstructionData::try_from(data)?;
        Ok(Self { accounts, instruction_data })
    }
}

impl<'a> Deposit<'a> {
    pub const DISCRIMINATOR: &'a u8 = &0;

    /// Move lamports from the owner's account into the vault.
    pub fn process(&self) -> ProgramResult {
        Transfer {
            from: self.accounts.owner,
            to: self.accounts.vault,
            lamports: self.instruction_data.amount,
        }
        .invoke()?;

        Ok(())

    }
}