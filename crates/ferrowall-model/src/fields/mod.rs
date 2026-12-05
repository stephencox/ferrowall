//! Field types: one file per class in `models/OPNsense/Base/FieldTypes`. `base_field.rs`
//! holds what every `BaseField` holds and does; each other file holds what its class
//! overrides. An area's own field types (`models/OPNsense/<Module>/FieldTypes`) live under
//! `<module>/`.

mod array_field;
pub mod auth;
mod auth_group_field;
mod authentication_server_field;
mod auto_number_field;
mod base64_field;
mod base_field;
mod base_list_field;
mod base_set_field;
mod boolean_field;
mod certificate_field;
mod configd_actions_field;
mod container_field;
mod core;
mod country_field;
mod csv_list_field;
mod description_field;
mod diagnostics;
mod dnsmasq;
mod email_field;
pub(crate) mod firewall;
mod hostname_field;
mod integer_field;
mod interface_field;
pub mod interfaces;
mod ip_port_field;
mod ipsec;
mod json_audit_field;
mod json_field;
mod json_key_value_store_field;
pub(crate) mod kea;
mod legacy_link_field;
mod mac_address_field;
mod model_relation_field;
mod network_alias_field;
mod network_field;
mod numeric_field;
mod openvpn;
mod option_field;
mod port_field;
mod protocol_field;
mod radvd;
mod routing;
mod strict_text_field;
mod text_field;
mod trust;
mod unbound;
mod unique_id_field;
mod update_only_text_field;
mod url_field;
mod virtual_ip_field;
mod wireguard;

use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::Value;

pub use base_field::{Case, Field, FieldState};

use crate::gettext::Catalog;
use crate::validation::Validator;
use crate::{Backend, Document, Error, ModelSource, OptionData};

/// What a field may read besides itself while it is loaded, shown or validated.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    /// The whole `config.xml`, for fields that list other sections (aliases, interfaces).
    pub document: &'a Document,
    pub system: &'a SystemFiles,
    pub backend: &'a dyn Backend,
    /// Other models, for `ModelRelationField`.
    pub models: &'a dyn ModelSource,
    /// The language `ControllerRoot::setLang()` chose, for what PHP passes to `gettext()`.
    pub catalog: &'a Catalog,
}

/// Where a field is being loaded: the model's class, and the other fields of the same
/// container by tag, with their values.
#[derive(Debug, Clone, Copy)]
pub struct Scope<'a> {
    pub model: &'a str,
    pub siblings: &'a [(String, String)],
}

/// The system files some field types read their options from. Each is read once.
#[derive(Debug, Default)]
pub struct SystemFiles {
    protocols: PathBuf,
    services: PathBuf,
    countries: PathBuf,
    /// Where the Trust helper's input files are written (0700, the files 0600).
    trust: PathBuf,
    /// Where the interfaces' dynamic settings are kept (`/tmp/<if>_router[v6]`, Autoconf).
    tmp: PathBuf,
    /// The GUI's own state (`/var/lib/php/tmp`, 26.7.10): the subsystems' dirty markers and
    /// the interfaces todo; the tmp directory itself when not set (a test's system).
    php_tmp: Option<PathBuf>,
    read: [OnceLock<String>; 3],
}

impl SystemFiles {
    /// The files on an OPNsense system.
    pub fn installed() -> SystemFiles {
        SystemFiles::with_paths(
            "/etc/protocols".into(),
            "/etc/services".into(),
            // AppConfig's contribDir, as CountryField reads it.
            "/usr/local/opnsense/contrib/iana/tzdata-iso3166.tab".into(),
            "/var/lib/ferrowall/trust".into(),
        )
        .with_tmp_dir("/tmp")
        .with_php_tmp_dir("/var/lib/php/tmp")
    }

    /// The same three files, all in `dir`.
    pub fn at(dir: &Path) -> SystemFiles {
        SystemFiles::with_paths(
            dir.join("protocols"),
            dir.join("services"),
            dir.join("tzdata-iso3166.tab"),
            // Never beside the files (a test's testdata): a directory of this process's own.
            std::env::temp_dir().join(format!("ferrowall-trust-{}", std::process::id())),
        )
        .with_tmp_dir(dir.join("tmp"))
    }

    fn with_paths(
        protocols: PathBuf,
        services: PathBuf,
        countries: PathBuf,
        trust: PathBuf,
    ) -> SystemFiles {
        SystemFiles {
            protocols,
            services,
            countries,
            trust,
            tmp: PathBuf::new(),
            php_tmp: None,
            read: Default::default(),
        }
    }

    /// The Trust helper's input directory.
    pub fn trust_dir(&self) -> &Path {
        &self.trust
    }

    /// Where the interfaces' dynamic settings (Autoconf's files) are read from.
    pub fn tmp_dir(&self) -> &Path {
        &self.tmp
    }

    /// Where the GUI keeps its own state: the dirty markers, the interfaces todo.
    pub fn php_tmp_dir(&self) -> &Path {
        self.php_tmp.as_deref().unwrap_or(&self.tmp)
    }

    /// The same files, the GUI's own state kept in `dir`.
    #[must_use]
    pub fn with_php_tmp_dir(mut self, dir: impl Into<PathBuf>) -> SystemFiles {
        self.php_tmp = Some(dir.into());
        self
    }

    /// The same files, Autoconf's read from `dir`.
    #[must_use]
    pub fn with_tmp_dir(mut self, dir: impl Into<PathBuf>) -> SystemFiles {
        self.tmp = dir.into();
        self
    }

    /// The same files, the Trust helper's input going to `dir`.
    #[must_use]
    pub fn with_trust_dir(mut self, dir: impl Into<PathBuf>) -> SystemFiles {
        self.trust = dir.into();
        self
    }

    /// `/etc/protocols`; a file that can't be read gives no options, as
    /// `file_get_contents()` returning false does.
    pub(crate) fn protocols(&self) -> &str {
        self.read[0].get_or_init(|| std::fs::read_to_string(&self.protocols).unwrap_or_default())
    }

    pub fn services(&self) -> &str {
        self.read[1].get_or_init(|| std::fs::read_to_string(&self.services).unwrap_or_default())
    }

    pub(crate) fn countries(&self) -> &str {
        self.read[2].get_or_init(|| std::fs::read_to_string(&self.countries).unwrap_or_default())
    }
}

/// The behaviour a `BaseField` subclass overrides. The defaults are `BaseField`'s own.
pub trait FieldType: Debug + Send + Sync {
    /// The PHP class, fully qualified.
    fn class(&self) -> &'static str;

    fn clone_box(&self) -> Box<dyn FieldType>;

    /// `isContainer()`: containers hold child fields and take no setters.
    fn is_container(&self) -> bool {
        false
    }

    /// `isArrayType()`.
    fn is_array(&self) -> bool {
        false
    }

    /// The value and default a new field starts with (`$internalValue`).
    fn initial_value(&self) -> &'static str {
        ""
    }

    /// The case a new field changes values to (`$internalChangeCase`).
    fn initial_change_case(&self) -> Option<Case> {
        None
    }

    /// Whether a new field is required before any setter (`$internalIsRequired`).
    fn initial_required(&self) -> bool {
        false
    }

    /// A setter of this class (`<Mask>` calls `setMask()`), named in lower case. `false`
    /// when the class has no such setter, which drops it as `getFieldObject()` does.
    fn configure(&mut self, _setter: &str, _data: &OptionData) -> Result<bool, Error> {
        Ok(false)
    }

    /// What the class's `setValue()` reads from the config besides the value (PortField's
    /// port aliases), taken once the field is configured; clones keep it.
    fn bind(&mut self, _ctx: &Context) {}

    /// `getMinimumvalue()` and `getMaximumvalue()` of a numeric field, as set.
    fn bounds(&self) -> Option<(String, String)> {
        None
    }

    /// The values the class remembered when loading ended (AliasReflector's
    /// `$postLoadValue`), for a class whose `setValue()` compares against them.
    fn post_load_value(&self) -> Option<&[String]> {
        None
    }

    /// `setValue()`.
    fn set_value(&self, state: &mut FieldState, value: &str) {
        state.store(value);
    }

    /// `setValue()` given the stored XML: every element of this field's tag in its section
    /// (PHP's `SimpleXMLElement` of them). The first one's text, unless the class reads more.
    fn load(&self, state: &mut FieldState, stored: &[&crate::Element]) {
        if let Some(first) = stored.first() {
            self.set_value(state, &first.text());
        }
    }

    /// [`FieldType::load`], given the stored element of the item or section the field
    /// belongs to, for a class that reads its siblings' stored XML.
    fn load_in(
        &self,
        state: &mut FieldState,
        stored: &[&crate::Element],
        _container: &crate::Element,
    ) {
        self.load(state, stored);
    }

    /// A value a sibling's load or set gives this field (`$this->getParentNode()->$property
    /// = ...`, or a sibling's own `setValue()` call).
    fn assign(&self, state: &mut FieldState, value: &str) {
        self.set_value(state, value);
    }

    /// `IStructuredInput`: `setNodes()` gives it an array, never a single value.
    fn is_structured(&self) -> bool {
        false
    }

    /// `setValue()` of the array `setNodes()` gives an `IStructuredInput` field.
    fn set_structured(&self, _state: &mut FieldState, _input: &Value) {}

    /// `__toString()`.
    fn display(&self, state: &FieldState) -> String {
        state.value.clone()
    }

    /// `getNodeData()`.
    fn node_data(&self, state: &FieldState, _ctx: &Context) -> Value {
        Value::String(self.display(state))
    }

    /// `getDescription()`.
    fn description(&self, state: &FieldState, _ctx: &Context) -> String {
        self.display(state)
    }

    /// `defaultValidationMessage()`.
    fn default_message(&self) -> &'static str {
        "Validation failed."
    }

    /// The validators this class adds after `BaseField::getValidators()`'s.
    fn validators(&self, _state: &FieldState, _ctx: &Context) -> Vec<Validator> {
        Vec::new()
    }

    /// Validators that read the field's siblings (`getParentNode()`) when validation runs,
    /// after the others.
    fn parent_validators(
        &self,
        _state: &FieldState,
        _ctx: &Context,
        _parent: &Field,
    ) -> Vec<Validator> {
        Vec::new()
    }

    /// `actionPostLoadingEvent()`, once the stored values are in.
    fn post_load(
        &mut self,
        _state: &mut FieldState,
        _ctx: &Context,
        _scope: Scope,
    ) -> Result<(), Error> {
        Ok(())
    }

    /// An array type's own `actionPostLoadingEvent()` over its items, before the template
    /// is taken.
    fn post_load_items(
        &mut self,
        _items: &mut Vec<(String, Field)>,
        _ctx: &Context,
    ) -> Result<(), Error> {
        Ok(())
    }

    /// When an array's items have each loaded, this field's state in every item, the
    /// template's too, in order, each with whether its item is virtual (the template of an
    /// array with nothing stored): for a field whose `actionPostLoadingEvent()` reads and
    /// sets its siblings in the other items (a counter in a static property).
    fn post_load_column(&self, _column: &mut [(&mut FieldState, bool)]) {}

    /// The rest of an array type's own `actionPostLoadingEvent()`, after `ArrayField`'s (the
    /// template taken and the static items added): over every item, the static ones too.
    fn after_static_children(&self, _items: &mut [(String, Field)]) {}

    /// An array type whose `actionPostLoadingEvent()` reads other parts of its own model
    /// (`getParentModel()`): its items, given that model's `getNodeContent()`. `true` when
    /// this field has any.
    fn relate_items_to_own_model(
        &mut self,
        _items: &mut [(String, Field)],
        _content: &Value,
    ) -> bool {
        false
    }

    /// `getStaticChildren()`: items listed but never stored, each a key and its values by
    /// field name.
    fn static_children(&self) -> Vec<(String, Vec<(&'static str, String)>)> {
        Vec::new()
    }

    /// Options taken from the model being loaded itself (`ModelRelationField` pointing at
    /// its own model), given that model's `getNodeContent()`. `true` when this field has any.
    fn relate_to_own_model(&mut self, _content: &Value) -> bool {
        false
    }

    /// `applyDefault()`. `siblings` are this field's values in the other items of its
    /// array, which `AutoNumberField` numbers from.
    fn apply_default(&self, state: &mut FieldState, _siblings: &[String]) {
        state.value = state.default.clone();
    }
}

/// The field type for a PHP class, or `None` when it isn't ported.
pub fn field_type(class: &str) -> Option<Box<dyn FieldType>> {
    use self::{
        array_field::ArrayField, auth_group_field::AuthGroupField,
        authentication_server_field::AuthenticationServerField, auto_number_field::AutoNumberField,
        base64_field::Base64Field, boolean_field::BooleanField,
        certificate_field::CertificateField, configd_actions_field::ConfigdActionsField,
        container_field::ContainerField, country_field::CountryField, csv_list_field::CSVListField,
        description_field::DescriptionField, email_field::EmailField,
        hostname_field::HostnameField, integer_field::IntegerField,
        interface_field::InterfaceField, ip_port_field::IPPortField,
        json_audit_field::JsonAuditField, json_field::JsonField,
        json_key_value_store_field::JsonKeyValueStoreField, legacy_link_field::LegacyLinkField,
        mac_address_field::MacAddressField, model_relation_field::ModelRelationField,
        network_alias_field::NetworkAliasField, network_field::NetworkField,
        numeric_field::NumericField, option_field::OptionField, port_field::PortField,
        protocol_field::ProtocolField, strict_text_field::StrictTextField, text_field::TextField,
        unique_id_field::UniqueIdField, update_only_text_field::UpdateOnlyTextField,
        url_field::UrlField, virtual_ip_field::VirtualIPField,
    };
    if let Some(kind) = self::auth::field_type(class) {
        return Some(kind);
    }
    if let Some(kind) = self::ipsec::field_type(class) {
        return Some(kind);
    }
    if let Some(kind) = self::wireguard::field_type(class) {
        return Some(kind);
    }
    if let Some(kind) = self::trust::field_type(class) {
        return Some(kind);
    }
    if let Some(kind) = self::routing::field_type(class) {
        return Some(kind);
    }
    if let Some(kind) = self::interfaces::field_type(class) {
        return Some(kind);
    }
    if let Some(kind) = self::diagnostics::field_type(class) {
        return Some(kind);
    }
    if let Some(kind) = self::firewall::field_type(class) {
        return Some(kind);
    }
    if let Some(kind) = self::openvpn::field_type(class) {
        return Some(kind);
    }
    if let Some(kind) = self::unbound::field_type(class) {
        return Some(kind);
    }
    if let Some(kind) = self::dnsmasq::field_type(class) {
        return Some(kind);
    }
    if let Some(kind) = self::kea::field_type(class) {
        return Some(kind);
    }
    if let Some(kind) = self::radvd::field_type(class) {
        return Some(kind);
    }
    if let Some(kind) = self::core::field_type(class) {
        return Some(kind);
    }
    let short = class.strip_prefix(r"OPNsense\Base\FieldTypes\")?;
    let kind: Box<dyn FieldType> = match short {
        "ArrayField" => Box::new(ArrayField),
        "AuthGroupField" => Box::new(AuthGroupField::default()),
        "AuthenticationServerField" => Box::new(AuthenticationServerField::default()),
        "AutoNumberField" => Box::new(AutoNumberField::default()),
        "Base64Field" => Box::new(Base64Field::default()),
        "BooleanField" => Box::new(BooleanField),
        "CertificateField" => Box::new(CertificateField::default()),
        "ConfigdActionsField" => Box::new(ConfigdActionsField::default()),
        "ContainerField" => Box::new(ContainerField),
        "CountryField" => Box::new(CountryField::default()),
        "CSVListField" => Box::new(CSVListField::default()),
        "HostnameField" => Box::new(HostnameField::default()),
        "InterfaceField" => Box::new(InterfaceField::default()),
        "IPPortField" => Box::new(IPPortField::default()),
        "MacAddressField" => Box::new(MacAddressField::default()),
        "ModelRelationField" => Box::new(ModelRelationField::default()),
        "NetworkAliasField" => Box::new(NetworkAliasField::default()),
        "NetworkField" => Box::new(NetworkField::default()),
        "OptionField" => Box::new(OptionField::default()),
        "PortField" => Box::new(PortField::default()),
        "ProtocolField" => Box::new(ProtocolField::default()),
        "DescriptionField" => Box::new(DescriptionField::default()),
        "EmailField" => Box::new(EmailField),
        "IntegerField" => Box::new(IntegerField::default()),
        "JsonField" => Box::new(JsonField),
        "JsonAuditField" => Box::new(JsonAuditField),
        "JsonKeyValueStoreField" => Box::new(JsonKeyValueStoreField::default()),
        "LegacyLinkField" => Box::new(LegacyLinkField::default()),
        "NumericField" => Box::new(NumericField::default()),
        "StrictTextField" => Box::new(StrictTextField::default()),
        "TextField" => Box::new(TextField::default()),
        "UniqueIdField" => Box::new(UniqueIdField),
        "UpdateOnlyTextField" => Box::new(UpdateOnlyTextField::default()),
        "UrlField" => Box::new(UrlField),
        "VirtualIPField" => Box::new(VirtualIPField::default()),
        _ => return None,
    };
    Some(kind)
}

/// `PortField::getWellKnown()`: each service PortField knows by name, with its port.
pub fn well_known_services() -> &'static [(&'static str, u16)] {
    &port_field::WELL_KNOWN
}

/// A setter's argument as the string PHP would pass for a text setter.
pub(crate) fn setter_text(data: &OptionData) -> &str {
    match data {
        OptionData::Text(text) => text,
        OptionData::Map(_) => "",
    }
}

/// `strtoupper(trim($value)) == 'Y'`.
pub(crate) fn setter_flag(data: &OptionData) -> bool {
    setter_text(data).trim().eq_ignore_ascii_case("y")
}

#[cfg(test)]
mod system_files_tests {
    use super::SystemFiles;
    use std::path::Path;

    /// 26.7.10 keeps the GUI's own state (the dirty markers, the interfaces todo) in
    /// `/var/lib/php/tmp`; a test's system keeps it in its tmp directory.
    #[test]
    fn the_guis_state_is_kept_in_var_lib_php_tmp() {
        assert_eq!(
            SystemFiles::installed().php_tmp_dir(),
            Path::new("/var/lib/php/tmp")
        );
        assert_eq!(SystemFiles::installed().tmp_dir(), Path::new("/tmp"));
        let lab = SystemFiles::at(Path::new("/lab")).with_tmp_dir("/lab/state");
        assert_eq!(lab.php_tmp_dir(), Path::new("/lab/state"));
    }
}
