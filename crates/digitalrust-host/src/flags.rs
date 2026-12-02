//! Local OpenFeature evaluation over DigitalRust's effective governed settings.

use digitalrust_runtime::configuration::{LiveSettings, SettingType, SettingsRegistry};
use open_feature::provider::{FeatureProvider, ProviderMetadata, ResolutionDetails};
use open_feature::{
    EvaluationContext, EvaluationError, EvaluationErrorCode, EvaluationReason, EvaluationResult,
    FlagMetadata, StructValue, async_trait,
};
use std::sync::Arc;

/// A read-only provider for an explicit list of eligible setting names.
/// Changes to values still go through the component's change engine.
pub struct SettingsProvider {
    live: Arc<LiveSettings>,
    eligible: &'static [&'static str],
    metadata: ProviderMetadata,
}

impl SettingsProvider {
    pub fn new(live: Arc<LiveSettings>, eligible: &'static [&'static str]) -> Self {
        Self {
            live,
            eligible,
            metadata: ProviderMetadata::new("digitalrust-live-settings"),
        }
    }

    fn flag(&self, key: &str) -> EvaluationResult<(Arc<SettingsRegistry>, String, SettingType)> {
        let (settings, revision) = self.live.snapshot();
        let setting = settings
            .setting(key)
            .filter(|s| self.eligible.contains(&key) && !s.secret && !s.restart)
            .ok_or_else(|| error(EvaluationErrorCode::FlagNotFound))?;
        Ok((settings, revision, setting.ty))
    }

    fn resolve<T>(
        &self,
        key: &str,
        expected: SettingType,
        read: impl FnOnce(&SettingsRegistry) -> T,
    ) -> EvaluationResult<ResolutionDetails<T>> {
        let (settings, revision, ty) = self.flag(key)?;
        if ty != expected {
            return Err(error(EvaluationErrorCode::TypeMismatch));
        }
        Ok(ResolutionDetails::builder()
            .value(read(&settings))
            .reason(EvaluationReason::Static)
            .flag_metadata(FlagMetadata::default().with_value("revision", revision))
            .build())
    }
}

fn error(code: EvaluationErrorCode) -> EvaluationError {
    EvaluationError::builder().code(code).build()
}

#[async_trait]
impl FeatureProvider for SettingsProvider {
    fn metadata(&self) -> &ProviderMetadata {
        &self.metadata
    }

    async fn resolve_bool_value(
        &self,
        key: &str,
        _: &EvaluationContext,
    ) -> EvaluationResult<ResolutionDetails<bool>> {
        self.resolve(key, SettingType::Bool, |s| s.bool(key))
    }

    async fn resolve_int_value(
        &self,
        key: &str,
        _: &EvaluationContext,
    ) -> EvaluationResult<ResolutionDetails<i64>> {
        self.resolve(key, SettingType::Integer, |s| s.integer(key))
    }

    async fn resolve_string_value(
        &self,
        key: &str,
        _: &EvaluationContext,
    ) -> EvaluationResult<ResolutionDetails<String>> {
        self.resolve(key, SettingType::Text, |s| s.text(key).to_owned())
    }

    async fn resolve_float_value(
        &self,
        key: &str,
        _: &EvaluationContext,
    ) -> EvaluationResult<ResolutionDetails<f64>> {
        self.flag(key)?;
        Err(error(EvaluationErrorCode::TypeMismatch))
    }

    async fn resolve_struct_value(
        &self,
        key: &str,
        _: &EvaluationContext,
    ) -> EvaluationResult<ResolutionDetails<StructValue>> {
        self.flag(key)?;
        Err(error(EvaluationErrorCode::TypeMismatch))
    }
}
