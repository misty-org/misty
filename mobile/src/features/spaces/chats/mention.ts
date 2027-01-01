/** The word being typed after an @, if that is what the person is writing. */
export const askedFor = (text: string) => /(?:^|\s)@([^@\n]{0,24})$/.exec(text)?.[1]?.toLowerCase();

/** The text with that word finished as someone's name. */
export const withMention = (text: string, name: string) => text.replace(/@[^@\n]*$/, `@${name} `);
