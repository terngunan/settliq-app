use soroban_sdk::contracterror;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum MerchantRegistryError {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    Unauthorized = 3,
    MerchantNotFound = 4,
    MerchantAlreadyExists = 5,
    InvalidName = 6,
    NameTooLong = 7,
    InvalidMetadata = 8,
    InvalidStatus = 9,
    InvalidAddress = 10,
}
