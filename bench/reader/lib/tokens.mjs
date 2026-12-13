// Tokens are counted with o200k_base, the tokenizer of OpenAI's current
// models, published and runnable offline. Anthropic's tokenizer is not
// published, so counts for Claude differ somewhat; ratios between readers move
// far less than the counts do.

import { getEncoding } from 'js-tiktoken';

const enc = getEncoding('o200k_base');

export const TOKENIZER = 'o200k_base';

export function tokens(text) {
  return text ? enc.encode(text, 'all').length : 0;
}
