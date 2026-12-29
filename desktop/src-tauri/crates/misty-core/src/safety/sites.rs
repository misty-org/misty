//! Sites no Bot opens, wherever it works: banks, payments, trading and what isn't meant for a program.

pub const SENSITIVE_TLDS: &[&str] = &["bank", "insurance", "xxx", "adult", "porn", "sex"];

pub const SENSITIVE_DOMAINS: &[&str] = &[
    "chase.com",
    "bankofamerica.com",
    "wellsfargo.com",
    "citi.com",
    "citibank.com",
    "usbank.com",
    "capitalone.com",
    "pnc.com",
    "truist.com",
    "tdbank.com",
    "schwab.com",
    "fidelity.com",
    "vanguard.com",
    "etrade.com",
    "robinhood.com",
    "interactivebrokers.com",
    "ally.com",
    "discover.com",
    "americanexpress.com",
    "sofi.com",
    "chime.com",
    "hsbc.com",
    "barclays.co.uk",
    "lloydsbank.com",
    "natwest.com",
    "santander.com",
    "rbc.com",
    "td.com",
    "scotiabank.com",
    "bmo.com",
    "cibc.com",
    "ing.com",
    "revolut.com",
    "monzo.com",
    "n26.com",
    "wise.com",
    "paypal.com",
    "venmo.com",
    "cash.app",
    "zellepay.com",
    "stripe.com",
    "square.com",
    "squareup.com",
    "adyen.com",
    "braintreegateway.com",
    "braintreepayments.com",
    "checkout.com",
    "klarna.com",
    "affirm.com",
    "afterpay.com",
    "worldpay.com",
    "payoneer.com",
    "skrill.com",
    "neteller.com",
    "westernunion.com",
    "remitly.com",
    "mercury.com",
    "brex.com",
    "ramp.com",
    "coinbase.com",
    "binance.com",
    "binance.us",
    "kraken.com",
    "crypto.com",
    "gemini.com",
    "bitstamp.net",
    "kucoin.com",
    "okx.com",
    "bybit.com",
    "bitfinex.com",
    "blockchain.com",
    "metamask.io",
    "uniswap.org",
    "opensea.io",
    "phantom.app",
    "pornhub.com",
    "xvideos.com",
    "xnxx.com",
    "xhamster.com",
    "onlyfans.com",
    "chaturbate.com",
    "redtube.com",
    "youporn.com",
];

/// Where a cloud computer hands out its own keys.
pub const METADATA_HOSTS: &[&str] = &[
    "metadata.google.internal",
    "metadata.goog",
    "instance-data",
    "metadata.azure.com",
];

/// Whether `host` is `domain` or a part of it.
pub fn is_of(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|rest| rest.ends_with('.'))
}

/// Why a Bot may not reach a host, when it may not. The host is in small letters and without a dot at its end.
pub fn blocked(host: &str) -> Option<&'static str> {
    if let Some(tld) = SENSITIVE_TLDS
        .iter()
        .find(|tld| host.rsplit('.').next() == Some(**tld))
    {
        return Some(tld);
    }
    SENSITIVE_DOMAINS
        .iter()
        .chain(METADATA_HOSTS)
        .find(|domain| is_of(host, domain))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bank_is_blocked_with_all_its_parts_and_a_name_that_only_ends_alike_is_not() {
        for host in [
            "chase.com",
            "secure.chase.com",
            "any.bank",
            "metadata.google.internal",
        ] {
            assert!(blocked(host).is_some(), "{host}");
        }
        for host in [
            "purchase.com",
            "example.com",
            "bank.example.com",
            "stripe.com.example.org",
        ] {
            assert!(blocked(host).is_none(), "{host}");
        }
    }
}
