//! LCSC as a part source.
//!
//! * [`LcscSource`]: LCSC through its documented, signed agent API (ADR-0032) behind
//!   [`PartSource`]. It needs an LCSC API key and secret, which LCSC issues on application;
//!   without them the source is `NeedsSetup` and makes no request.
//! * [`LcscSlot`]: the placeholder for contexts that have no credential store (for example the
//!   agent harness). It is always `Disabled` ("not connected"), never calls anything and
//!   returns no records.
//!
//! EAK does not use unofficial, private or undocumented LCSC endpoints and does not scrape.

use super::record_from_sourcing;
use crate::part::{PartKey, PartRecord, SourceId};
use crate::source::{
    Capabilities, PartQuery, PartSource, SourceAnswer, SourceError, SourceKind, SourceStatus,
};
use eak_manufacturing::distributor_api::{CredentialSource, APPLY_URL};
use eak_manufacturing::provider::{ErrorKind, ProviderError, SupplierProvider};
use std::sync::Arc;

/// The LCSC slot (see the module documentation).
#[derive(Debug, Clone, Copy, Default)]
pub struct LcscSlot;

impl LcscSlot {
    pub const ID: &'static str = "supplier:lcsc";
    pub const STATUS_TEXT: &'static str = "not connected";

    fn not_connected() -> SourceError {
        SourceError::Unavailable("LCSC is not connected; no request made".into())
    }
}

impl PartSource for LcscSlot {
    fn id(&self) -> SourceId {
        SourceId::new(Self::ID)
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Network
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }
    fn status(&self) -> SourceStatus {
        SourceStatus::Disabled
    }
    fn status_text(&self) -> String {
        Self::STATUS_TEXT.to_string()
    }
    fn terms(&self) -> String {
        "LCSC: not connected here; the LCSC adapter (LcscSource) needs LCSC API credentials from the desktop credential store".into()
    }
    fn search(&self, _q: &PartQuery) -> Result<SourceAnswer, SourceError> {
        Err(Self::not_connected())
    }
    fn fetch(&self, _key: &PartKey) -> Result<Option<PartRecord>, SourceError> {
        Err(Self::not_connected())
    }
}

/// LCSC through its documented, signed agent API (ADR-0032; the client is
/// `eak_manufacturing::distributor_api::DistributorApi`, which implements
/// [`SupplierProvider`]). The API needs an account: LCSC issues a key and secret on
/// application, and EAK ships none. Status follows the credential store on every call:
/// * no credentials: `NeedsSetup`, and the provider is **never called**;
/// * the store fails: `Error`, never called;
/// * credentials present: `Ready`; answers become records whose offers carry LCSC's stock and
///   price breaks with the retrieval time, and listings without a manufacturer and MPN are
///   reported, not dropped.
///
/// Matching is the resolver's: by normalised (manufacturer, MPN) only, never by the LCSC
/// number. No private or undocumented endpoint and no scraping is used.
pub struct LcscSource {
    provider: Arc<dyn SupplierProvider>,
    credentials: Arc<dyn CredentialSource>,
}

impl LcscSource {
    pub const TERMS: &'static str = "LCSC data through the documented agent API (ADR-0032); stock and prices are LCSC's statement at the retrieval time, not a quote or a reservation";

    pub fn new(
        provider: Arc<dyn SupplierProvider>,
        credentials: Arc<dyn CredentialSource>,
    ) -> LcscSource {
        LcscSource {
            provider,
            credentials,
        }
    }

    fn id_() -> SourceId {
        SourceId::new(LcscSlot::ID)
    }
}

fn source_error(e: ProviderError) -> SourceError {
    match e.kind {
        ErrorKind::BadQuery => SourceError::BadQuery(e.to_string()),
        ErrorKind::Unusable => SourceError::Failed(e.to_string()),
        _ => SourceError::Unavailable(e.to_string()),
    }
}

impl PartSource for LcscSource {
    fn id(&self) -> SourceId {
        Self::id_()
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
        match self.credentials.credentials() {
            Ok(Some(_)) => SourceStatus::Ready,
            Ok(None) => SourceStatus::NeedsSetup(format!(
                "LCSC API key and secret are not set; LCSC issues them on application at {APPLY_URL}"
            )),
            Err(e) => SourceStatus::Error(format!("credential store: {e}")),
        }
    }
    fn terms(&self) -> String {
        Self::TERMS.to_string()
    }
    fn search(&self, q: &PartQuery) -> Result<SourceAnswer, SourceError> {
        let status = self.status();
        if status != SourceStatus::Ready {
            return Err(SourceError::Unavailable(format!(
                "LCSC is not ready, so no request was made: {}",
                self.status_text()
            )));
        }
        if q.text.is_empty() {
            return Err(SourceError::BadQuery("empty query".into()));
        }
        let id = Self::id_();
        let mut answer = SourceAnswer::default();
        let found = match self.provider.search(&q.text) {
            Ok(found) => found,
            Err(e) if e.kind == ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(source_error(e)),
        };
        for r in found {
            match record_from_sourcing(&id, Self::TERMS, &r) {
                Ok(p) => answer.records.push(p),
                Err(why) => answer.unkeyed.push(why),
            }
        }
        Ok(answer)
    }
    fn fetch(&self, key: &PartKey) -> Result<Option<PartRecord>, SourceError> {
        let answer = self.search(&PartQuery::new(key.mpn()))?;
        Ok(answer.records.into_iter().find(|r| &r.key == key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::resolve;

    #[test]
    fn lcsc_slot_is_disabled_not_connected_and_never_answers() {
        let s = LcscSlot;
        assert_eq!(s.status(), SourceStatus::Disabled);
        assert_eq!(s.status_text(), "not connected");
        assert_eq!(s.capabilities(), Capabilities::default());
        assert!(matches!(
            s.search(&PartQuery::new("TPS2051")),
            Err(SourceError::Unavailable(_))
        ));
        let r = resolve(&[&s], &PartQuery::new("TPS2051"));
        assert!(r.parts.is_empty() && r.suggestions.is_empty());
        assert_eq!(r.sources.len(), 1);
        assert_eq!(r.sources[0].status, SourceStatus::Disabled);
    }

    use eak_manufacturing::distributor_api::{Credentials, FixedCredentials};
    use eak_manufacturing::sourcing::{PriceBreak, SourcingRecord, VerificationState};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A recorded answer (fixture written for the test, not a captured LCSC response).
    fn listing(part: &str, mpn: Option<&str>, maker: Option<&str>) -> SourcingRecord {
        SourcingRecord {
            provider: "distributor".into(),
            source_url: format!("fixture://lcsc/{part}"),
            retrieved_at_unix_s: 1_800_000_000,
            raw_sha256: format!("sha-{part}"),
            raw_bytes: 1,
            distributor_part: Some(part.into()),
            mpn: mpn.map(str::to_string),
            manufacturer: maker.map(str::to_string),
            package: Some("SOT-23-5".into()),
            category: Some("Power / LDO".into()),
            description: Some("LDO regulator".into()),
            datasheet_url: None,
            specs: vec![],
            stock: Some(4200),
            price_breaks: vec![PriceBreak {
                min_quantity: 10,
                unit_price: "0.0712".into(),
                currency: "USD".into(),
            }],
            missing: vec![],
            rejected: vec![],
            datasheet: None,
            attestation: None,
            state: VerificationState::SearchHit,
        }
    }

    struct Recorded {
        calls: AtomicUsize,
        answer: Result<Vec<SourcingRecord>, ProviderError>,
    }

    impl SupplierProvider for Recorded {
        fn name(&self) -> &str {
            "distributor"
        }
        fn lookup(&self, _part: &str) -> Result<SourcingRecord, ProviderError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Err(ProviderError {
                provider: "distributor".into(),
                kind: ErrorKind::NotFound,
                message: "not used".into(),
            })
        }
        fn search(&self, _query: &str) -> Result<Vec<SourcingRecord>, ProviderError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.answer.clone()
        }
    }

    fn source(
        creds: Option<Credentials>,
        answer: Result<Vec<SourcingRecord>, ProviderError>,
    ) -> (LcscSource, Arc<Recorded>) {
        let p = Arc::new(Recorded {
            calls: AtomicUsize::new(0),
            answer,
        });
        let s = LcscSource::new(p.clone(), Arc::new(FixedCredentials(creds)));
        (s, p)
    }

    #[test]
    fn without_credentials_lcsc_needs_setup_and_is_never_called() {
        let (s, p) = source(None, Ok(vec![listing("C1", Some("X1"), Some("M"))]));
        assert!(matches!(s.status(), SourceStatus::NeedsSetup(_)));
        assert!(s.status_text().starts_with("needs setup: LCSC API key"));
        let r = resolve(&[&s], &PartQuery::new("X1"));
        assert!(r.parts.is_empty());
        assert!(s.search(&PartQuery::new("X1")).is_err());
        assert_eq!(
            p.calls.load(Ordering::SeqCst),
            0,
            "no request without credentials"
        );
    }

    #[test]
    fn with_credentials_answers_become_keyed_records_with_dated_offers() {
        let creds = Credentials::new("key-1234", "secret").unwrap();
        let (s, p) = source(
            Some(creds),
            Ok(vec![
                listing("C1", Some("X1"), Some("Maker")),
                listing("C2", Some("X1"), None),
            ]),
        );
        assert_eq!(s.status(), SourceStatus::Ready);
        let r = resolve(&[&s], &PartQuery::new("X1").with_manufacturer("Maker"));
        assert_eq!(r.parts.len(), 1);
        let rec = &r.parts[0].part.records[0];
        assert_eq!(rec.provenance.source.as_str(), LcscSlot::ID);
        assert_eq!(rec.offers[0].stock, Some(4200));
        assert_eq!(rec.offers[0].retrieved_at_unix_s, 1_800_000_000);
        assert_eq!(rec.offers[0].supplier_pn.as_deref(), Some("C1"));
        assert_eq!(
            r.sources[0].unkeyed.len(),
            1,
            "a listing without a maker is reported"
        );
        assert_eq!(p.calls.load(Ordering::SeqCst), 1);
        let key = PartKey::new("Maker", "X1").unwrap();
        assert!(s.fetch(&key).unwrap().is_some());
    }

    #[test]
    fn provider_errors_are_reported_not_hidden() {
        let creds = Credentials::new("key-1234", "secret").unwrap();
        let err = |kind| ProviderError {
            provider: "distributor".into(),
            kind,
            message: "fixture".into(),
        };
        let (s, _) = source(Some(creds.clone()), Err(err(ErrorKind::RateLimited)));
        assert!(matches!(
            s.search(&PartQuery::new("X1")),
            Err(SourceError::Unavailable(_))
        ));
        let (s, _) = source(Some(creds), Err(err(ErrorKind::NotFound)));
        assert!(s.search(&PartQuery::new("X1")).unwrap().records.is_empty());
    }
}
