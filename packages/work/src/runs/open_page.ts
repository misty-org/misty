/** The page of Misty the person has open beside a chat, as it was when they sent a message. */
export interface OpenPage {
  name: string;
  facts: { label: string; value: string }[];
  /** What a web page says. Someone else wrote it. */
  text?: string;
  /** The website the text is from. */
  site?: string;
}
