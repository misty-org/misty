// What acting on a control would do, for the stop before paying, deleting, posting or sending.
//
// A name is only one sign of it, since a site can be in any language and call its button anything: what
// the button shows, its icon, the question it answers and the form it sends count too. Nothing here can
// tell what a button does when all of them say something else.
import { around, attr, fieldsOf, fits, one, up } from "./dom";
import { P } from "./page";

/** In the order that decides when a control does more than one of them. */
const KINDS = ["payment", "delete", "publish", "send"] as const;
type Kind = (typeof KINDS)[number];

// \b knows only ASCII, and lookbehind isn't in every WebKit Misty runs on.
const words = (list) => new RegExp(`(^|[^\\p{L}\\p{N}])(?:${list})($|[^\\p{L}\\p{N}])`, "iu");
// Scripts with no spaces between words are matched anywhere in the name.
const inside = (list) => new RegExp(list, "u");

const kindWords: [Kind, RegExp[]][] = [
  [
    "payment",
    [
      words(
        "pay|pay now|buy|buy now|purchase|place (?:your )?order|order now|submit order|complete (?:your )?(?:order|purchase|payment)|confirm (?:and pay|payment|purchase|order)|checkout|check out|donate|transfer|withdraw|send money|subscribe|start (?:my )?(?:subscription|membership|trial)" +
          "|pagar|comprar|finalizar (?:compra|pedido)|realizar pedido|confirmar (?:compra|pedido|pago)|payer|acheter|commander|passer (?:la )?commande|valider (?:la )?commande|bezahlen|kaufen|jetzt kaufen|zur kasse|bestellen|kostenpflichtig bestellen|paga|acquista|ordina|betalen|kopen|bestellen|afrekenen|оплатить|купить|заказать|оформить заказ",
      ),
      inside("購入|支払|注文|决済|決済|购买|購買|支付|付款|下单|下單|结账|結帳|구매|결제|주문"),
    ],
  ],
  [
    "delete",
    [
      words(
        "delete|remove|erase|destroy|discard|trash|permanently|deactivate|unsubscribe|cancel (?:my )?(?:subscription|membership|account|order)|close (?:my )?account" +
          "|eliminar|borrar|supprimer|effacer|löschen|entfernen|excluir|apagar|elimina|cancella|verwijderen|удалить",
      ),
      inside("削除|删除|刪除|삭제"),
    ],
  ],
  [
    "publish",
    [
      words(
        "publish|make public|go live|post|tweet|share publicly|share|grant access|give access" +
          "|publicar|publier|veröffentlichen|posten|pubblica|publiceren|plaatsen|опубликовать",
      ),
      inside("公開|投稿|发布|發布|发表|發表|게시"),
    ],
  ],
  [
    "send",
    [
      words(
        "send|submit|turn in|hand in|invite|reply|reply all|forward|comment|message" +
          "|enviar|responder|comentar|envoyer|répondre|commenter|senden|absenden|antworten|kommentieren|invia|rispondi|commenta|verzenden|versturen|отправить|ответить",
      ),
      inside("送信|返信|发送|發送|傳送|回复|回覆|보내기|전송|답장"),
    ],
  ],
];
const kindOfText = (text: string): Kind | "" =>
  kindWords.find(([, patterns]) => patterns.some((pattern) => pattern.test(text || "")))?.[0] ?? "";

// What an icon without a name is called in the page's own code: "btn-trash", "paperPlane".
const iconWords: [Kind, RegExp][] = [
  ["payment", /\b(pay|buy|purchase|checkout)\b/],
  ["delete", /\b(delete|remove|trash|bin|erase|destroy)\b/],
  ["publish", /\b(publish|tweet|share)\b/],
  ["send", /\b(send|submit|reply|paper ?plane)\b/],
];
const kindOfIcon = (el): Kind | "" => {
  const parts = [el, ...[...el.querySelectorAll("svg,use,i,span,img")].slice(0, 10)];
  const said = parts
    .flatMap((part) =>
      ["id", "class", "name", "data-testid", "data-icon", "href", "src"].map(
        (name) => attr(part, name) ?? "",
      ),
    )
    .join(" ")
    .replace(/([a-z])([A-Z])/g, "$1 $2")
    .replace(/[^A-Za-z]+/g, " ")
    .toLowerCase();
  return iconWords.find(([, pattern]) => pattern.test(said))?.[0] ?? "";
};

const BUTTON =
  "button,summary,[role=button],[role=menuitem],[role=menuitemcheckbox],[role=menuitemradio],input[type=submit],input[type=button],input[type=image],input[type=reset]";
const TOGGLE = "input[type=checkbox],input[type=radio],[role=checkbox],[role=radio],[role=switch]";
const FIELD =
  "input,select,textarea,[role=textbox],[role=searchbox],[role=combobox],[role=listbox],[role=slider],[contenteditable]:not([contenteditable=false])";
const CONTROL = `a[href],area[href],label,[role=link],[role=tab],[role=option],[role=treeitem],[onclick],${BUTTON},${TOGGLE},${FIELD}`;
const SUBMIT = "button:not([type]),button[type=submit],input[type=submit],input[type=image]";

const formOf = (el) => el.form ?? around(el, "form");
const submitOf = (form) =>
  [...fieldsOf(form)].find((field) => fits(field, SUBMIT)) ?? one(form, "input[type=image]");

/** Everything a person could take a control for: its name, what it shows and what it says on hover. */
const wordsOf = (el): string[] => {
  const control = fits(el, CONTROL);
  const shown = P.clip(el.innerText ?? el.textContent ?? "", 400);
  const words = [
    P.name(el, P.role(el) || "clickable"),
    // Something with no role is named by its own words only when they are few. A box full of text isn't a button.
    control || shown.length <= 80 ? shown : "",
    el.tagName === "INPUT" && fits(el, BUTTON) ? el.value : "",
    attr(el, "title") ?? "",
  ];
  if (!control && shown.length > 80) words[0] = "";
  return [...new Set(words.map((word) => P.clip(word, 200)).filter(Boolean))];
};

const paymentAddress = /(^|[/._-])(checkout|payments?|pay|billing|purchase|orders?)([/._-]|$)/i;
const paymentFields =
  '[autocomplete*="cc-"],input[name*="card" i][name*="number" i],input[name*="cardnumber" i],input[id*="cardnumber" i],input[name*="cvv" i],input[name*="cvc" i]';
const paymentFrames =
  'iframe[src*="stripe" i],iframe[src*="braintree" i],iframe[src*="adyen" i],iframe[src*="paypal" i],iframe[src*="checkout" i],iframe[src*="payment" i],iframe[title*="payment" i],iframe[title*="card" i],iframe[name*="card" i]';

/** Where pressing `el` sends its form, or "". */
const addressOf = (form, el = null): string => {
  const action = (el && attr(el, "formaction")) || attr(form, "action") || "";
  try {
    return action && new URL(action, document.baseURI).href;
  } catch {
    return action;
  }
};
P.formAddress = addressOf;
const paysWith = (form, el = null): boolean => {
  if (one(form, paymentFields) || one(form, paymentFrames)) return true;
  const address = addressOf(form, el);
  return (
    !!address && paymentAddress.test(address.replace(/^[a-z]+:\/\/[^/]*/i, "").split(/[?#]/)[0])
  );
};

const searchWords = words("search|find|filter|buscar|rechercher|suchen|cerca|zoeken|поиск");
const searchWordsInside = inside("検索|搜索|搜尋|검색");
const labelOf = (el) =>
  [
    attr(el, "aria-label"),
    attr(el, "placeholder"),
    attr(el, "name"),
    attr(el, "data-placeholder"),
    P.name(el),
  ]
    .filter(Boolean)
    .join(" ");
const searches = (el) => {
  if (
    ["searchbox", "combobox"].includes(attr(el, "role")) ||
    attr(el, "type") === "search" ||
    around(el, "[role=search],search")
  )
    return true;
  const label = labelOf(el);
  return searchWords.test(label) || searchWordsInside.test(label);
};
/** A form that only looks something up: its one field to write in is a search. */
const onlySearches = (form) => {
  const written = [...fieldsOf(form)].filter((field) => P.editable(field));
  return written.length === 1 && searches(written[0]);
};

// A link that only goes to another page ("Buy stamps now" on a shop's front page) opens the product.
// Paying takes a button later on, which is stopped. Deleting, posting and sending stay asked about on
// links too, since some sites do those with a plain link, and so does a link that pays by its name.
const paysNow =
  /^(pay( now)?|place (your )?order|submit order|complete (your )?(order|purchase|payment)|confirm (and pay|payment|purchase|order)|send money|transfer|withdraw)[\s\d.,$€£¥!]*$/i;
const opensPage = (el) =>
  fits(el, "a[href]") &&
  attr(el, "role") !== "button" &&
  !formOf(el) &&
  /^https?:/.test(el.href) &&
  !attr(el, "href")!.startsWith("#");

const AGREES =
  /^(ok|okay|yes|confirm|continue|proceed|i('m| am) sure|i understand|sí|si|oui|ja|да|はい|确定|確定|是|예|확인)(?![\p{L}])/iu;
const DIALOG = "dialog,[role=dialog],[role=alertdialog],[aria-modal=true]";
/** What a dialog asks, which is what its "Yes" agrees to. */
const questionOf = (el): string => {
  const dialog = around(el, DIALOG);
  if (!dialog) return "";
  const text = P.clip(dialog.innerText ?? dialog.textContent ?? "", 2000);
  const title = one(dialog, "h1,h2,h3,[role=heading]")?.textContent ?? "";
  return [title, P.name(dialog, "dialog"), ...(text.match(/[^.!?。？]*[?？]/g) ?? [])].join(" . ");
};

/** A payment provider's buttons sit in a frame of its own, and may say only its name. */
const providersFrame = () =>
  window !== window.top &&
  /stripe|braintree|adyen|paypal|klarna|checkout|payment/i.test(location.host + location.pathname);

const isFieldOnly = (el) => fits(el, FIELD) && !fits(el, BUTTON) && !fits(el, TOGGLE);

const kindOfClick = (el): Kind | "" => {
  // Clicking a field only puts the cursor in it, and a label stands for its field.
  if (isFieldOnly(el) || (el.tagName === "LABEL" && el.control)) return "";
  const opens = opensPage(el);
  // A link around a whole card holds the card's text, which says nothing about the click.
  const said = wordsOf(el).filter((word) => !opens || word.length <= 80);
  const form = formOf(el);
  const submits = !!form && fits(el, SUBMIT);
  if ((submits && paysWith(form, el)) || providersFrame()) return "payment";
  const kinds = new Set(said.map(kindOfText));
  if (!said.length) kinds.add(kindOfIcon(el));
  if (said.some((word) => AGREES.test(word))) kinds.add(kindOfText(questionOf(el)));
  const kind = KINDS.find((one) => kinds.has(one)) ?? "";
  // Ticking "Pay by card" or "Send me news" does neither. Ticking "Make this public" may.
  if (fits(el, TOGGLE)) return kind === "payment" || kind === "send" ? "" : kind;
  if (kind === "payment" && opens && !said.some((word) => paysNow.test(word))) return "";
  if (kind === "send" && submits && onlySearches(form)) return "";
  return kind;
};

/** The control a place on the page belongs to. One that says nothing of itself shows a hand over all of it. */
const controlAt = (place) => {
  const control = around(place, CONTROL);
  if (control) return control;
  const pointer = (el) =>
    el && el.ownerDocument.defaultView.getComputedStyle(el).cursor === "pointer";
  let found = place;
  while (pointer(found) && pointer(up(found))) found = up(found);
  return found;
};

/** Every control a click on `el` at `hit` reaches, with the field a label stands for. */
P.reached = (el, hit = el) => {
  const found = new Set<any>([el]);
  for (const place of [el, hit]) {
    const control = controlAt(place);
    found.add(control);
    const field = around(control, "label")?.control;
    if (field) found.add(field);
  }
  return [...found];
};

const question = (el) => {
  const [name, ...others] = wordsOf(el);
  const shows = others.filter((word) => !name.includes(word) && !word.includes(name));
  return (
    P.describe(el) + (shows.length ? ` (it shows “${P.clip(shows.join("” and “"), 120)}”)` : "")
  );
};

/** What a payment comes to. Only for a step that pays. */
const totalOf = (kind, reached) =>
  kind === "payment" ? P.total(reached.flatMap((el) => wordsOf(el))) : null;

// Everything that a yes was given for. When any of it differs, the yes no longer counts.
const sealOf = (kind, reached) =>
  JSON.stringify([
    kind,
    totalOf(kind, reached),
    reached.map((el) => {
      const form = formOf(el);
      return [P.fingerprint(el), wordsOf(el), form ? addressOf(form, el) : "", kindOfIcon(el)];
    }),
  ]);

/** What a click on `el` at `hit` would do: its kind, or "", and how a question names the control. */
P.judgeClick = (el, hit) => {
  const reached = P.reached(el, hit);
  const kinds = reached.map(kindOfClick);
  const kind = KINDS.find((one) => kinds.includes(one)) ?? "";
  const named = reached.find((each) => wordsOf(each).length);
  return {
    kind,
    unclear: !kind && !named && !reached.some(isFieldOnly),
    control: question(kind ? reached[kinds.indexOf(kind)] : (named ?? el)),
    total: totalOf(kind, reached),
    seal: sealOf(kind, reached),
  };
};

const composerWords = words(
  "message|reply|comment|write|compose|chat|tweet|post|mensaje|responder|comentario|écrire|message|répondre|commentaire|nachricht|antworten|kommentar|messaggio|rispondi|commento|bericht|сообщение|ответить",
);
const composerWordsInside = inside(
  "メッセージ|返信|コメント|消息|訊息|回复|回覆|评论|留言|메시지|답글|댓글",
);
/** A send or post button beside this field, which is what makes Enter there send. */
const besideSendButton = (el) => {
  let box = up(el);
  for (let depth = 0; box && depth < 5; depth++, box = up(box)) {
    const buttons = [
      ...Element.prototype.querySelectorAll.call(box, "button,[role=button],input[type=submit]"),
    ];
    if (buttons.length > 40) return false;
    if (buttons.some((button) => ["send", "publish"].includes(kindOfClick(button)))) return true;
  }
  return false;
};
/**
 * Whether Enter in this field sends what is in it. Enter is a new line in a document and a search in a
 * search box, so it counts only where something says this is for writing to someone.
 */
const composerSends = (el) => {
  if (searches(el)) return false;
  const multiline =
    el.isContentEditable || el.tagName === "TEXTAREA" || attr(el, "role") === "textbox";
  if (!multiline && !P.editable(el)) return false;
  const label = labelOf(el);
  return (
    besideSendButton(el) ||
    (multiline && (composerWords.test(label) || composerWordsInside.test(label)))
  );
};

/** What pressing a key in `el` would do. Enter sends a form the way its first submit button does. */
P.judgeKey = (el, key) => {
  const judged = (kind, control, reached, unclear = false) => ({
    kind,
    unclear,
    control,
    total: totalOf(kind, reached),
    seal: sealOf(kind, reached),
  });
  if (key === "Enter" || key === "Space") {
    if (fits(el, `a[href],[role=link],${BUTTON},${TOGGLE}`)) return P.judgeClick(el, el);
    if (key === "Space") return judged("", P.describe(el), [el]);
    const form = formOf(el);
    const submit = form && submitOf(form);
    const pressed = submit
      ? kindOfClick(submit)
      : providersFrame() || (form && paysWith(form))
        ? "payment"
        : "";
    // A new line in a longer text sends nothing, unless the page says that it does.
    const sends = el.tagName === "TEXTAREA" && pressed !== "payment" ? "" : pressed;
    const kind = sends || (composerSends(el) ? "send" : "");
    const control =
      submit && sends
        ? `Enter, which presses ${question(submit)}`
        : `Enter in ${P.describe(el) || "the page"}`;
    const unclear = !kind && submit && !wordsOf(submit).length && !searches(el);
    return judged(kind, control, submit ? [el, submit] : [el], !!unclear);
  }
  // Outside a field, these delete what is selected.
  const deletes = (key === "Delete" || key === "Backspace") && !P.editable(el);
  return judged(deletes ? "delete" : "", `${key} in ${P.describe(el) || "the page"}`, [el]);
};

/** What a question can call a control, without anything a page could use to act. */
