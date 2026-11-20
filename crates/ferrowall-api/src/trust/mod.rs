//! System: Trust: the helper, and the Authorities, Certificates and Revocation controllers.

pub mod ca;
pub mod helper;

pub fn routes(api: &mut crate::mvc::router::Endpoints) {
    ca::routes(api);
}
