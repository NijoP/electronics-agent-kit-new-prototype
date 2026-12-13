//! Pluggable live distributor and datasheet lookup adapters.
//!
//! Bridges any [`eak_manufacturing::provider::SupplierProvider`] (such as `DistributorApi`
//! or a custom distributor HTTP client) and optional [`DatasheetAdapter`] into
//! [`crate::source::PartSource`]. Unconfigured adapters report [`SourceStatus::NeedsSetup`]
//! and never perform network requests or fabricate part records.

use crate::part::{DatasheetRef, PartKey, PartRecord, SourceId};
use crate::source::{
    Capabilities, PartQuery, PartSource, SourceAnswer, SourceError, SourceKind, SourceStatus,
};
use crate::sources::sourcing_record_to_part;
use eak_manufacturing::provider::{ErrorKind, SupplierProvider};
use std::sync::Arc;

/// Pluggable datasheet lookup adapter for enriching parts with datasheet links/metadata.
pub trait DatasheetAdapter: Send + Sync {
    fn lookup_datasheet(&self, manufacturer: &str, mpn: &str) -> Option<DatasheetRef>;
}

/// Pluggable live distributor + datasheet adapter implementing [`PartSource`].
pub struct LiveDistributorAdapter {
    id: SourceId,
    terms: String,
    provider: Option<Arc<dyn SupplierProvider>>,
    datasheet: Option<Arc<dyn DatasheetAdapter>>,
    setup_reason: String,
}

impl LiveDistributorAdapter {
    /// Create an unconfigured adapter that reports `SourceStatus::NeedsSetup` and makes
    /// zero network requests.
    pub fn unconfigured(id: &str, setup_reason: &str) -> Self {
        Self {
            id: SourceId::new(id),
            terms: "unconfigured distributor adapter".into(),
            provider: None,
            datasheet: None,
            setup_reason: setup_reason.to_string(),
        }
    }

    /// Create a configured adapter backed by a live `SupplierProvider`.
    pub fn new(id: &str, terms: &str, provider: Arc<dyn SupplierProvider>) -> Self {
        Self {
            id: SourceId::new(id),
            terms: terms.to_string(),
            provider: Some(provider),
            datasheet: None,
            setup_reason: String::new(),
        }
    }

    /// Attach a pluggable datasheet lookup adapter.
    pub fn with_datasheet_adapter(mut self, adapter: Arc<dyn DatasheetAdapter>) -> Self {
        self.datasheet = Some(adapter);
        self
    }

    fn enrich(&self, mut record: PartRecord) -> PartRecord {
        if let Some(ds) = &self.datasheet {
            if record.datasheets.is_empty() {
                if let Some(found) =
                    ds.lookup_datasheet(record.key.manufacturer(), record.key.mpn())
                {
                    record.datasheets.push(found);
                }
            }
        }
        record
    }
}

impl PartSource for LiveDistributorAdapter {
    fn id(&self) -> SourceId {
        self.id.clone()
    }

    fn kind(&self) -> SourceKind {
        SourceKind::Network
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            definitions: false,
            parameters: true,
            offers: true,
            datasheets: true,
        }
    }

    fn status(&self) -> SourceStatus {
        if self.provider.is_some() {
            SourceStatus::Ready
        } else {
            SourceStatus::NeedsSetup(self.setup_reason.clone())
        }
    }

    fn terms(&self) -> String {
        self.terms.clone()
    }

    fn search(&self, query: &PartQuery) -> Result<SourceAnswer, SourceError> {
        let Some(provider) = &self.provider else {
            return Err(SourceError::Unavailable(self.setup_reason.clone()));
        };
        if query.text.trim().is_empty() {
            return Err(SourceError::BadQuery("empty query".into()));
        }
        let records = provider.search(&query.text).map_err(|e| match e.kind {
            ErrorKind::BadQuery => SourceError::BadQuery(e.message),
            ErrorKind::Offline | ErrorKind::NeedsCredentials | ErrorKind::RateLimited => {
                SourceError::Unavailable(e.message)
            }
            _ => SourceError::Failed(e.message),
        })?;
        let mut answer = SourceAnswer::default();
        for rec in records.into_iter().take(query.limit) {
            match sourcing_record_to_part(&self.id, &self.terms, &rec) {
                Ok(part) => answer.records.push(self.enrich(part)),
                Err(why) => answer.unkeyed.push(why),
            }
        }
        Ok(answer)
    }

    fn fetch(&self, key: &PartKey) -> Result<Option<PartRecord>, SourceError> {
        let q = PartQuery::new(key.mpn()).with_manufacturer(key.manufacturer());
        let ans = self.search(&q)?;
        Ok(ans.records.into_iter().find(|r| &r.key == key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::resolve;
    use eak_manufacturing::provider::ProviderError;
    use eak_manufacturing::sourcing::{PriceBreak, SourcingRecord, Spec, VerificationState};

    struct MockProvider;
    impl SupplierProvider for MockProvider {
        fn name(&self) -> &str {
            "mock-dist"
        }
        fn lookup(&self, _part: &str) -> Result<SourcingRecord, ProviderError> {
            Err(ProviderError {
                provider: "mock-dist".into(),
                kind: ErrorKind::NotFound,
                message: "not found".into(),
            })
        }
        fn search(&self, query: &str) -> Result<Vec<SourcingRecord>, ProviderError> {
            if !query.contains("STM32") {
                return Ok(vec![]);
            }
            Ok(vec![SourcingRecord {
                provider: "mock-dist".into(),
                source_url: "https://mock.invalid/parts/STM32F411RET6".into(),
                retrieved_at_unix_s: 1_700_000_000,
                raw_sha256: "abc123".into(),
                raw_bytes: 128,
                distributor_part: Some("C12345".into()),
                manufacturer: Some("STMicroelectronics".into()),
                mpn: Some("STM32F411RET6".into()),
                description: Some("ARM Cortex-M4 MCU 512KB Flash".into()),
                category: Some("Microcontrollers".into()),
                package: Some("LQFP-64".into()),
                stock: Some(250),
                price_breaks: vec![PriceBreak {
                    min_quantity: 1,
                    unit_price: "3.45".into(),
                    currency: "USD".into(),
                }],
                specs: vec![Spec {
                    name: "Core".into(),
                    value: "Cortex-M4".into(),
                }],
                datasheet_url: None,
                missing: vec![],
                rejected: vec![],
                datasheet: None,
                attestation: None,
                state: VerificationState::SearchHit,
            }])
        }
    }

    struct MockDatasheet;
    impl DatasheetAdapter for MockDatasheet {
        fn lookup_datasheet(&self, _manufacturer: &str, mpn: &str) -> Option<DatasheetRef> {
            Some(DatasheetRef::url(&format!(
                "https://datasheets.invalid/{mpn}.pdf"
            )))
        }
    }

    #[test]
    fn unconfigured_adapter_reports_needs_setup() {
        let adapter = LiveDistributorAdapter::unconfigured("live-dist", "no API key configured");
        assert_eq!(
            adapter.status(),
            SourceStatus::NeedsSetup("no API key configured".into())
        );
        let res = resolve(&[&adapter], &PartQuery::new("STM32F411RET6"));
        assert!(res.parts.is_empty());
        assert_eq!(res.sources.len(), 1);
        assert!(matches!(res.sources[0].status, SourceStatus::NeedsSetup(_)));
    }

    #[test]
    fn configured_adapter_resolves_offers_specs_and_datasheets() {
        let adapter = LiveDistributorAdapter::new(
            "live-dist",
            "Mock distributor API",
            Arc::new(MockProvider),
        )
        .with_datasheet_adapter(Arc::new(MockDatasheet));
        assert_eq!(adapter.status(), SourceStatus::Ready);
        let res = resolve(&[&adapter], &PartQuery::new("STM32F411RET6"));
        assert_eq!(res.parts.len(), 1);
        let part = &res.parts[0].part;
        assert!(part.key.mpn().eq_ignore_ascii_case("STM32F411RET6"));
        assert_eq!(part.records[0].offers.len(), 1);
        assert_eq!(part.records[0].offers[0].stock, Some(250));
        assert_eq!(part.records[0].datasheets.len(), 1);
        assert_eq!(
            part.records[0].datasheets[0].url.as_deref(),
            Some("https://datasheets.invalid/STM32F411RET6.pdf")
        );
    }
}
