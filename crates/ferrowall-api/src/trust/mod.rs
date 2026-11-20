//! System: Trust: the helper, and the Authorities, Certificates and Revocation controllers.

pub mod ca;
pub mod cert;
pub mod crl;
pub mod helper;
pub mod settings;

pub fn routes(api: &mut crate::mvc::router::Endpoints) {
    ca::routes(api);
    cert::routes(api);
    crl::routes(api);
    settings::routes(api);
}
