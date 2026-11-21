//! The delegation a Firewall field type that extends a base type shares: every method the
//! base class has, passed to the base, so each subclass names only what it overrides.

/// Implements the `FieldType` methods listed for `$field`'s inner base type, in the body
/// of an `impl FieldType`.
macro_rules! inherit {
    ($inner:ident; $($method:ident),* $(,)?) => {
        $(inherit!(@one $inner $method);)*
    };
    (@one $inner:ident configure) => {
        fn configure(
            &mut self,
            setter: &str,
            data: &$crate::OptionData,
        ) -> Result<bool, $crate::Error> {
            self.$inner.configure(setter, data)
        }
    };
    (@one $inner:ident set_value) => {
        fn set_value(&self, state: &mut $crate::fields::FieldState, value: &str) {
            self.$inner.set_value(state, value);
        }
    };
    (@one $inner:ident post_load) => {
        fn post_load(
            &mut self,
            state: &mut $crate::fields::FieldState,
            ctx: &$crate::fields::Context,
            scope: $crate::fields::Scope,
        ) -> Result<(), $crate::Error> {
            self.$inner.post_load(state, ctx, scope)
        }
    };
    (@one $inner:ident node_data) => {
        fn node_data(
            &self,
            state: &$crate::fields::FieldState,
            ctx: &$crate::fields::Context,
        ) -> serde_json::Value {
            self.$inner.node_data(state, ctx)
        }
    };
    (@one $inner:ident description) => {
        fn description(
            &self,
            state: &$crate::fields::FieldState,
            ctx: &$crate::fields::Context,
        ) -> String {
            self.$inner.description(state, ctx)
        }
    };
    (@one $inner:ident default_message) => {
        fn default_message(&self) -> &'static str {
            self.$inner.default_message()
        }
    };
    (@one $inner:ident validators) => {
        fn validators(
            &self,
            state: &$crate::fields::FieldState,
            ctx: &$crate::fields::Context,
        ) -> Vec<$crate::validation::Validator> {
            self.$inner.validators(state, ctx)
        }
    };
    (@one $inner:ident initial_value) => {
        fn initial_value(&self) -> &'static str {
            self.$inner.initial_value()
        }
    };
}

pub(super) use inherit;
