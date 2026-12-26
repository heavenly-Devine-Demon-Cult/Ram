import {
  BUILTINS,
  BUILTINS_DV,
  DV,
  EN,
  SA,
  TYPES_DV,
  TYPES_EN,
  TYPES_SA,
} from '@/lib/ram-grammar';

export type TokenType =
  | 'comment'
  | 'string'
  | 'number'
  | 'keyword'
  | 'type'
  | 'builtin'
  | 'function'
  | 'operator'
  | 'punctuation'
  | 'plain';

export interface Token {
  type: TokenType;
  value: string;
}

const KEYWORDS = new Set([...EN, ...SA, ...DV]);
const TYPES = new Set([...TYPES_EN, ...TYPES_SA, ...TYPES_DV]);
const BUILTIN_NAMES = new Set([...BUILTINS, ...BUILTINS_DV]);

const IDENT_START = /[\p{L}_]/u;
const IDENT_PART = /[\p{L}\p{N}_]/u;
const TWO_CHAR_OPS = new Set(['->', '=>', '..', '==', '!=', '<=', '>=', '&&', '||', '+=', '-=', '*=', '/=', '%=']);
const PUNCTUATION = new Set(['[', ']', '{', '}', '(', ')', ',', ';', ':', '.']);
const OPERATORS = new Set(['+', '-', '*', '/', '%', '<', '>', '=', '!', '|', '&', '?']);

function classifyIdentifier(word: string, nextChar: string): TokenType {
  if (KEYWORDS.has(word)) return 'keyword';
  if (TYPES.has(word)) return 'type';
  if (BUILTIN_NAMES.has(word)) return 'builtin';
  if (nextChar === '(') return 'function';
  return 'plain';
}

/** Lightweight browser tokenizer for the playground editor. */
export function tokenizeRam(source: string): Token[] {
  const tokens: Token[] = [];
  let i = 0;

  while (i < source.length) {
    const ch = source[i];

    // Line comment
    if (ch === '/' && source[i + 1] === '/') {
      const end = source.indexOf('\n', i);
      const stop = end === -1 ? source.length : end;
      tokens.push({ type: 'comment', value: source.slice(i, stop) });
      i = stop;
      continue;
    }

    // String literal
    if (ch === '"') {
      let j = i + 1;
      while (j < source.length) {
        if (source[j] === '\\') {
          j += 2;
          continue;
        }
        if (source[j] === '"') {
          j += 1;
          break;
        }
        if (source[j] === '\n') break;
        j += 1;
      }
      tokens.push({ type: 'string', value: source.slice(i, j) });
      i = j;
      continue;
    }

    // Number literal
    if (/[0-9]/.test(ch)) {
      const match = /^\d[\d_]*(?:\.[\d_]+)?/.exec(source.slice(i));
      const value = match ? match[0] : ch;
      tokens.push({ type: 'number', value });
      i += value.length;
      continue;
    }

    // Identifier / keyword
    if (IDENT_START.test(ch)) {
      let j = i + 1;
      while (j < source.length && IDENT_PART.test(source[j])) j += 1;
      const word = source.slice(i, j);
      let k = j;
      while (k < source.length && (source[k] === ' ' || source[k] === '\t')) k += 1;
      const nextChar = source[k] ?? '';
      tokens.push({ type: classifyIdentifier(word, nextChar), value: word });
      i = j;
      continue;
    }

    // Whitespace
    if (/\s/.test(ch)) {
      let j = i + 1;
      while (j < source.length && /\s/.test(source[j])) j += 1;
      tokens.push({ type: 'plain', value: source.slice(i, j) });
      i = j;
      continue;
    }

    // Two-character operators
    const pair = source.slice(i, i + 2);
    if (TWO_CHAR_OPS.has(pair)) {
      tokens.push({ type: 'operator', value: pair });
      i += 2;
      continue;
    }

    if (PUNCTUATION.has(ch)) {
      tokens.push({ type: 'punctuation', value: ch });
      i += 1;
      continue;
    }

    if (OPERATORS.has(ch)) {
      tokens.push({ type: 'operator', value: ch });
      i += 1;
      continue;
    }

    tokens.push({ type: 'plain', value: ch });
    i += 1;
  }

  return tokens;
}

export const TOKEN_CLASS: Record<TokenType, string> = {
  comment: 'text-[#7c8578] italic',
  string: 'text-[#d9a374]',
  number: 'text-[#b6c98a]',
  keyword: 'text-[#e08a6d]',
  type: 'text-[#d7b56d]',
  builtin: 'text-[#8fb9c9]',
  function: 'text-[#e2d5b0]',
  operator: 'text-[#a9b0a5]',
  punctuation: 'text-[#8d948a]',
  plain: 'text-[#e6e4dc]',
};
