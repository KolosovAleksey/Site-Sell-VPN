use askama::Template;

use crate::filters;
use crate::{
    models::{Order, Stats, Tariff, WhitelistEntry, WhitelistMeta},
    services::{probe::ProbeTarget, whitelist::Format},
};

#[derive(Clone, Debug)]
pub struct PageMeta {
    pub title: String,
    pub description: String,
    pub canonical: String,
    pub nav: &'static str,
}

impl PageMeta {
    pub fn new(
        site_url: &str,
        title: &str,
        description: &str,
        path: &str,
        nav: &'static str,
    ) -> Self {
        Self {
            title: title.to_owned(),
            description: description.to_owned(),
            canonical: format!("{}{path}", site_url.trim_end_matches('/')),
            nav,
        }
    }
}

macro_rules! page {
    ($name:ident, $path:literal { $($field:ident : $ty:ty),* $(,)? }) => {
        #[derive(Template)]
        #[template(path = $path)]
        pub struct $name {
            pub page: PageMeta,
            pub demo: bool,
            $(pub $field: $ty,)*
        }
    };
}

pub struct CategoryTab {
    pub slug: String,
    pub label: &'static str,
    pub active: bool,
}

pub struct PaymentMethodView {
    pub id: &'static str,
    pub title: &'static str,
    pub hint: &'static str,
}

pub struct FormatView {
    pub slug: &'static str,
    pub label: &'static str,
    pub filename: &'static str,
}

impl From<Format> for FormatView {
    fn from(format: Format) -> Self {
        Self {
            slug: format.slug(),
            label: format.label(),
            filename: format.filename(),
        }
    }
}

pub struct LegalSection {
    pub title: &'static str,
    pub paragraphs: Vec<String>,
}

pub struct CheckoutFormView {
    pub name: String,
    pub email: String,
    pub telegram: String,
    pub payment_method: String,
    pub promo_code: String,
    pub agree: bool,
}

impl Default for CheckoutFormView {
    fn default() -> Self {
        Self {
            name: String::new(),
            email: String::new(),
            telegram: String::new(),
            payment_method: "sbp".to_owned(),
            promo_code: String::new(),
            agree: false,
        }
    }
}

#[derive(Default)]
pub struct CheckoutErrors {
    pub name: Option<String>,
    pub email: Option<String>,
    pub telegram: Option<String>,
    pub payment: Option<String>,
    pub promo: Option<String>,
    pub agree: Option<String>,
}

impl CheckoutErrors {
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.email.is_none()
            && self.telegram.is_none()
            && self.payment.is_none()
            && self.promo.is_none()
            && self.agree.is_none()
    }
}

page!(IndexPage, "index.html" {
    tariffs: Vec<Tariff>,
    probe_targets: &'static [ProbeTarget],
    whitelist_count: i64,
    whitelist_updated: String,
});

page!(TariffsPage, "tariffs.html" {
    tariffs: Vec<Tariff>,
    tabs: Vec<CategoryTab>,
});

page!(CheckoutPage, "checkout.html" {
    tariff: Tariff,
    form: CheckoutFormView,
    errors: CheckoutErrors,
    payment_methods: Vec<PaymentMethodView>,
});

page!(OrderPage, "order.html" {
    order: Order,
    expired: bool,
});

page!(CabinetLoginPage, "cabinet_login.html" {
    key: String,
    error: Option<String>,
});

page!(CabinetPage, "cabinet.html" {
    order: Order,
    sub_url: String,
    qr_svg: Option<String>,
    has_whitelist: bool,
    formats: Vec<FormatView>,
    days_left: i64,
    progress: u8,
    expired: bool,
});

page!(LegalPage, "legal.html" {
    heading: String,
    updated: String,
    sections: Vec<LegalSection>,
});

page!(ErrorPage, "error.html" {
    status: u16,
    title: String,
    message: String,
});

page!(AdminLoginPage, "admin/login.html" {
    error: Option<String>,
});

page!(AdminDashboardPage, "admin/dashboard.html" {
    stats: Stats,
    recent: Vec<Order>,
    whitelist: WhitelistMeta,
});

page!(AdminOrdersPage, "admin/orders.html" {
    orders: Vec<Order>,
    tabs: Vec<CategoryTab>,
});

page!(AdminWhitelistPage, "admin/whitelist.html" {
    entries: Vec<WhitelistEntry>,
    error: Option<String>,
    notice: Option<String>,
    domain: String,
    category: String,
    comment: String,
});
