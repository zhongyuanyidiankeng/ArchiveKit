//! Format backends. M2a ships ZIP reading, M2b adds ZIP writing;
//! M2c adds TAR / TAR.GZ / GZ; M3 adds 7Z.

pub mod gz;
pub mod sevenz;
pub mod sevenz_write;
pub mod tar;
pub mod zip;
pub mod zip_write;
