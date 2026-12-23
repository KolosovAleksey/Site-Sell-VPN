use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Vpn,
    Whitelist,
    Combo,
}

impl Category {
    pub const ALL: [Self; 3] = [Self::Vpn, Self::Whitelist, Self::Combo];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vpn => "vpn",
            Self::Whitelist => "whitelist",
            Self::Combo => "combo",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Vpn => "VPN",
            Self::Whitelist => "Белые списки",
            Self::Combo => "Комбо",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|category| category.as_str() == value)
    }

    pub fn includes_whitelist(self) -> bool {
        matches!(self, Self::Whitelist | Self::Combo)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OrderStatus {
    Pending,
    Active,
    Cancelled,
}

impl OrderStatus {
    pub const ALL: [Self; 3] = [Self::Pending, Self::Active, Self::Cancelled];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Active => "active",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "Ожидает оплаты",
            Self::Active => "Активен",
            Self::Cancelled => "Отменён",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == value)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Tariff {
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub category: Category,
    pub description: String,
    pub months: i64,
    pub devices: i64,
    pub price_rub: i64,
    pub old_price_rub: Option<i64>,
    pub badge: Option<String>,
    pub features: Vec<String>,
    pub sort_order: i64,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Order {
    pub id: i64,
    pub key: String,
    pub tariff_id: i64,
    pub tariff_name: String,
    pub tariff_slug: String,
    pub tariff_category: Category,
    pub months: i64,
    pub customer_name: String,
    pub email: String,
    pub telegram: Option<String>,
    pub payment_method: String,
    pub promo_code: Option<String>,
    pub subtotal_rub: i64,
    pub discount_rub: i64,
    pub total_rub: i64,
    pub status: OrderStatus,
    pub token: String,
    pub created_at: DateTime<Utc>,
    pub paid_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
}

impl Order {
    pub fn is_expired(&self) -> bool {
        self.expires_at.is_some_and(|expires| expires <= Utc::now())
    }

    pub fn days_left(&self) -> i64 {
        self.expires_at
            .map(|expires| (expires - Utc::now()).num_days().max(0))
            .unwrap_or(0)
    }

    pub fn period_progress(&self) -> u8 {
        let (Some(paid), Some(expires)) = (self.paid_at, self.expires_at) else {
            return 0;
        };
        let total = (expires - paid).num_seconds();
        if total <= 0 {
            return 100;
        }
        let elapsed = (Utc::now() - paid).num_seconds();
        ((elapsed * 100 / total).clamp(0, 100)) as u8
    }
}

#[derive(Debug, Clone)]
pub struct NewOrder {
    pub tariff_id: i64,
    pub customer_name: String,
    pub email: String,
    pub telegram: Option<String>,
    pub payment_method: String,
    pub promo_id: Option<i64>,
    pub subtotal_rub: i64,
    pub discount_rub: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PromoKind {
    Percent,
    Fixed,
}

impl PromoKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Percent => "percent",
            Self::Fixed => "fixed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "percent" => Some(Self::Percent),
            "fixed" => Some(Self::Fixed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Promo {
    pub id: i64,
    pub code: String,
    pub kind: PromoKind,
    pub value: i64,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct WhitelistEntry {
    pub id: i64,
    pub domain: String,
    pub category: String,
    pub comment: Option<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WhitelistMeta {
    pub count: i64,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TariffStat {
    pub name: String,
    pub orders: i64,
    pub revenue_rub: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Stats {
    pub total_orders: i64,
    pub active_orders: i64,
    pub pending_orders: i64,
    pub cancelled_orders: i64,
    pub revenue_rub: i64,
    pub conversion: u8,
    pub by_tariff: Vec<TariffStat>,
}
