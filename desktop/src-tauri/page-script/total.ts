// What a payment on this page comes to, as far as the page says it. The person's limit for purchases goes by this, so
// whatever isn't plain counts as not known, and then the person is asked.
import { P } from "./page";

const CURRENCIES: Record<string, string> = {
  "€": "EUR",
  "£": "GBP",
  "¥": "JPY",
  "₹": "INR",
  $: "USD",
};
const SIGN =
  "(?:US|CA|AU?|NZ|HK|S|R|MX)?\\$|€|£|¥|₹|\\b(?:USD|EUR|GBP|JPY|INR|CAD|AUD|NZD|CHF|SEK|NOK|DKK|PLN|MXN|BRL|SGD|HKD)\\b";
const NUMBER = "\\d{1,3}(?:[.,'\\u00a0\\u202f ]\\d{3})+(?:[.,]\\d{1,2})?|\\d+(?:[.,]\\d{1,2})?";
const amountBefore = new RegExp(`(${SIGN})\\s?(${NUMBER})(?![\\d.,]*\\d)`, "g");
const amountAfter = new RegExp(`(${NUMBER})\\s?(${SIGN})`, "g");
const TOTAL =
  /(?<!sub[- ]?)total|amount due|due (today|now)|order amount|you(’|'| wi)ll pay|to pay|gesamt|summe|importe|montant|totale|totaal|итого|к оплате|合計|总计|總計|합계/i;
const REPEATS =
  /renew|recurring|subscription|free trial|(per|every|each|a|\/) ?(day|week|month|mo|quarter|year|yr)\b|monthly|yearly|annual|weekly|instal?lments?/i;

const centsOf = (written: string): number => {
  const decimal = /[.,](\d{1,2})$/.exec(written);
  const whole = (decimal ? written.slice(0, decimal.index) : written).replace(/\D/g, "");
  return Number(whole) * 100 + (decimal ? Number(decimal[1].padEnd(2, "0")) : 0);
};
const currencyOf = (sign: string): string => CURRENCIES[sign] ?? sign.toUpperCase();

type Amount = { cents: number; currency: string };
const amountsIn = (text: string): Amount[] => {
  const before = [...text.matchAll(amountBefore)];
  const found = before.length
    ? before.map(([, sign, number]) => [sign, number])
    : [...text.matchAll(amountAfter)].map(([, number, sign]) => [sign, number]);
  return found.map(([sign, number]) => ({
    cents: centsOf(number),
    currency: currencyOf(sign),
  }));
};

/** The highest total the page and the button name, or null when they name none or several currencies. */
P.total = (said: string[]): (Amount & { repeats: boolean }) | null => {
  // A frame of a payment provider knows only its own part.
  if (window !== window.top) return null;
  const shown: string = document.body?.innerText ?? document.body?.textContent ?? "";
  const lines = shown
    .slice(0, 200_000)
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
  const amounts = said.flatMap(amountsIn);
  lines.forEach((line, at) => {
    if (!TOTAL.test(line)) return;
    const beside = amountsIn(line);
    amounts.push(...(beside.length ? beside : amountsIn(lines.slice(at + 1, at + 3).join("\n"))));
  });
  if (!amounts.length || amounts.some(({ currency }) => currency !== amounts[0].currency))
    return null;
  return {
    cents: Math.max(...amounts.map(({ cents }) => cents)),
    currency: amounts[0].currency,
    repeats: REPEATS.test(shown) || said.some((word) => REPEATS.test(word)),
  };
};
