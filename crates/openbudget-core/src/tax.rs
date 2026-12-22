//! Multi-jurisdiction tax rule packs for tax years 2025 and 2026:
//! - UK (`GB`): Self Assessment (England/NI/Wales & Scotland, PA taper,
//!   savings & dividend stack, Class 4 NIC, student loans) and Corporation Tax
//!   (19%/25%, 3/200 marginal relief, associated companies, s455).
//! - US (`US`): Federal Form 1040 under OBBBA (2025 & 2026 brackets, standard
//!   deduction, IRS Tax Table under $100,000, SE tax, QBI, NIIT, C-corp 21%).
//! - Germany (`DE`): §32a EStG exact integer tariff (2025 & 2026), splitting,
//!   Soli Milderungszone, Kirchensteuer, Gewerbesteuer + §35 credit, GmbH KSt.
//! - Nigeria (`NG`): Nigeria Tax Act 2025 (2026 bands, s.30 rent relief, CIT
//!   0%/30% with ₦50m/₦100m conflict warning, 4% development levy, 7.5% VAT).
//! - Universal fallback for additional jurisdictions.
//!
//! All money is integer minor units; rates are basis points. Zero `f64` math.

pub mod countries;
pub mod de;
pub mod gb;
pub mod model;
pub mod ng;
pub mod pack;
pub mod profile;
pub mod reference;
pub mod rules;
pub mod universal;
pub mod us;
