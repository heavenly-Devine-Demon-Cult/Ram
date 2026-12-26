/**
 * TextMate grammar for RAM.
 *
 * Shared by Astro's Markdown/MDX Shiki pipeline and the server-side
 * CodeBlock component. It mirrors the keyword, type and builtin tables in
 * the compiler (`src/lexicon.rs`, `src/builtins.rs`) closely enough for
 * documentation highlighting. It does not parse or validate programs.
 */

const DEVANAGARI = '\\u0900-\\u097F';

const EN = [
  'fn', 'struct', 'enum', 'trait', 'impl', 'match', 'import', 'use', 'pub',
  'let', 'mut', 'if', 'else', 'while', 'for', 'in', 'return', 'break', 'continue',
  'true', 'false',
];
const SA = [
  'kriya', 'kriyā', 'rachana', 'racanā', 'varga', 'milana', 'agama', 'āgama',
  'lakshana', 'lakṣaṇa', 'anushthana', 'anuṣṭhāna', 'upayoga', 'prakasha', 'prakāśa',
  'dhruva', 'cara', 'yadi', 'anyatha', 'anyathā', 'yavat', 'yāvat',
  'prati', 'madhye', 'phala', 'viram', 'punah', 'punaḥ', 'satya', 'asatya',
];
const DV = [
  'क्रिया', 'रचना', 'वर्ग', 'मिलन', 'आगम', 'उपयोग', 'प्रकाश',
  'लक्षण', 'अनुष्ठान', 'ध्रुव', 'चर', 'यदि', 'अन्यथा',
  'यावत्', 'प्रति', 'मध्ये', 'फल', 'विरम्', 'पुनः', 'सत्य', 'असत्य',
];

const TYPES_EN = ['Int', 'Float', 'Bool', 'Str', 'Unit', 'Option', 'Result', 'Map'];
const TYPES_SA = ['purnanka', 'pūrṇāṅka', 'dashamsha', 'daśāṃśa', 'tarka', 'vakya', 'vākya', 'shunya', 'śūnya'];
const TYPES_DV = ['पूर्णाङ्क', 'दशांश', 'तर्क', 'वाक्य', 'शून्य'];

const BUILTINS = [
  'print', 'println', 'likh', 'likh_pankti', 'likh_paṅkti',
  'len', 'maap', 'māp', 'abs', 'shuddha', 'śuddha', 'sqrt', 'vargamula', 'vargamūla',
  'push', 'yojay', 'pop', 'apanay', 'args', 'yukti',
  'read_line', 'patha_pankti', 'paṭha_paṅkti', 'read_all', 'patha_sarvam', 'paṭha_sarvam',
  'is_int', 'purnanka_asti', 'pūrṇāṅka_asti', 'is_float', 'dashamsha_asti', 'daśāṃśa_asti',
  'try_to_int', 'purnanka_pariksha', 'pūrṇāṅka_parīkṣā',
  'try_to_float', 'dashamsha_pariksha', 'daśāṃśa_parīkṣā',
  'codepoint', 'varnanka', 'varṇāṅka', 'from_codepoint', 'varnanka_akshara', 'varṇāṅka_akṣara',
  'read_file', 'patha_patra', 'paṭha_patra', 'write_file', 'likh_patra',
  'read_lines', 'patha_panktayah', 'paṭha_paṅktayaḥ', 'write_lines', 'likh_panktayah', 'likh_paṅktayaḥ',
  'to_upper', 'maha_akshara', 'mahā_akṣara', 'to_lower', 'laghu_akshara', 'laghu_akṣara',
  'env', 'paryavarana', 'paryāvaraṇa', 'env_exists', 'paryavarana_asti', 'paryāvaraṇa_asti',
  'to_str', 'vakya_kuru', 'vākya_kuru', 'to_int', 'purnanka_kuru', 'pūrṇāṅka_kuru',
  'to_float', 'dashamsha_kuru', 'daśāṃśa_kuru', 'exit', 'nirgama',
  'split', 'vibhaj', 'join', 'sanyojay', 'saṃyojay', 'trim', 'shodhay', 'śodhay',
  'trim_start', 'adi_shodhay', 'ādi_śodhay', 'trim_end', 'anta_shodhay', 'anta_śodhay',
  'repeat', 'punaravritti', 'punarāvṛtti', 'contains', 'antargata',
  'replace', 'parivartay', 'index_of', 'suchi', 'sūcī', 'fmt', 'samskara', 'saṃskāra',
  'starts_with', 'purvapada', 'pūrvapada', 'ends_with', 'uttarapada',
  'file_exists', 'patra_asti', 'append_file', 'sanyojay_patra', 'saṃyojay_patra',
  'remove_file', 'apanay_patra', 'floor', 'bhumi', 'bhūmi', 'ceil', 'vitana', 'vitāna',
  'round', 'vritta', 'vṛtta', 'min', 'nyunatama', 'nyūnatama', 'max', 'adhikatama',
  'sort', 'kramay', 'reverse', 'viparyay',
  'map_set', 'kosh_nikshepay', 'kośa_nikṣepay', 'map_get', 'kosh_praap', 'kośa_prāp',
  'map_has', 'kosh_asti', 'kośa_asti', 'map_remove', 'kosh_apanay', 'kośa_apanay',
  'map_keys', 'kosh_kunjikah', 'kośa_kuñjikāḥ', 'map_values', 'kosh_mulya', 'kośa_mūlya',
  'map_clear', 'kosh_rikt', 'kośa_rikt',
  'map', 'pratyek_parivartay', 'pratyeka_parivartay', 'filter', 'pratyek_chayana', 'pratyeka_cayana',
  'reduce', 'sankalan', 'saṅkalana', 'sort_by', 'kramay_anusar', 'kramay_anusāra',
  'any', 'kashchit', 'kaścit', 'all', 'sakala', 'find', 'anveshay', 'anveṣay',
  'flat_map', 'pratyek_vistara', 'pratyeka_vistāra',
];
const BUILTINS_DV = [
  'लिख्', 'लिख्_पङ्क्ति', 'माप', 'शुद्ध', 'वर्गमूल', 'योजय', 'अपनय',
  'युक्ति', 'पठ_पङ्क्ति', 'पठ_सर्वम्', 'पूर्णाङ्क_अस्ति', 'दशांश_अस्ति',
  'पूर्णाङ्क_परीक्षा', 'दशांश_परीक्षा', 'वर्णाङ्क', 'वर्णाङ्क_अक्षर',
  'पठ_पत्र', 'लिख्_पत्र', 'पठ_पङ्क्तयः', 'लिख्_पङ्क्तयः',
  'महा_अक्षर', 'लघु_अक्षर', 'पर्यावरण', 'पर्यावरण_अस्ति',
  'वाक्य_कुरु', 'पूर्णाङ्क_कुरु', 'दशांश_कुरु', 'निर्गम', 'विभज्',
  'संयोजय', 'शोधय', 'आदि_शोधय', 'अन्त_शोधय', 'पुनरावृत्ति',
  'अन्तर्गत', 'परिवर्तय', 'सूची', 'संस्कार', 'पूर्वपद', 'उत्तरपद',
  'पत्र_अस्ति', 'संयोजय_पत्र', 'अपनय_पत्र', 'भूमि', 'वितान', 'वृत्त',
  'न्यूनतम', 'अधिकतम', 'क्रमय', 'विपर्यय',
  'कोश_निक्षेपय', 'कोश_प्राप्', 'कोश_अस्ति', 'कोश_अपनय',
  'कोश_कुञ्जिकाः', 'कोश_मूल्य', 'कोश_रिक्त',
  'प्रत्येक_परिवर्तय', 'प्रत्येक_चयन', 'संकलन', 'क्रमय_अनुसार',
  'कश्चित्', 'सकल', 'अन्वेषय', 'प्रत्येक_विस्तार',
];

const words = (list: string[], boundary = '\\b') =>
  `${boundary}(?:${list.join('|')})${boundary}`;

export { EN, SA, DV, TYPES_EN, TYPES_SA, TYPES_DV, BUILTINS, BUILTINS_DV };

export const ramGrammar = {
  name: 'ram',
  scopeName: 'source.ram',
  patterns: [
    { include: '#comments' },
    { include: '#strings' },
    { include: '#numbers' },
    { include: '#keywords' },
    { include: '#types' },
    { include: '#builtins' },
    { include: '#declarations' },
    { include: '#functions' },
    { include: '#operators' },
    { include: '#punctuation' },
  ],
  repository: {
    comments: {
      patterns: [
        { name: 'comment.line.double-slash.ram', match: '//.*$' },
        { name: 'comment.block.ram', begin: '/\\*', end: '\\*/' },
      ],
    },
    strings: {
      name: 'string.quoted.double.ram',
      begin: '"',
      end: '"',
      patterns: [
        { name: 'constant.character.escape.ram', match: '\\\\.' },
        { name: 'invalid.illegal.ram', match: '\\n' },
      ],
    },
    numbers: {
      patterns: [
        { name: 'constant.numeric.float.ram', match: '\\b\\d[\\d_]*\\.[\\d_]+\\b' },
        { name: 'constant.numeric.integer.ram', match: '\\b\\d[\\d_]*\\b' },
      ],
    },
    keywords: {
      patterns: [
        { name: 'keyword.control.ram', match: words(EN) },
        { name: 'keyword.control.sanskrit.ram', match: words(SA) },
        { name: 'keyword.control.devanagari.ram', match: `(?:${DV.join('|')})` },
        { name: 'constant.language.ram', match: '(?<![A-Za-z0-9_])_(?![A-Za-z0-9_])' },
      ],
    },
    types: {
      patterns: [
        { name: 'storage.type.ram', match: words(TYPES_EN) },
        { name: 'storage.type.sanskrit.ram', match: words(TYPES_SA) },
        { name: 'storage.type.devanagari.ram', match: `(?:${TYPES_DV.join('|')})` },
      ],
    },
    builtins: {
      patterns: [
        { name: 'support.function.builtin.ram', match: words(BUILTINS) },
        { name: 'support.function.builtin.devanagari.ram', match: `(?:${BUILTINS_DV.join('|')})` },
      ],
    },
    declarations: {
      patterns: [
        {
          name: 'meta.function.ram',
          match: `\\b(?:fn|kriya|kriyā)\\b(?:\\s+)([A-Za-z_][A-Za-z0-9_]*)`,
          captures: { '1': { name: 'entity.name.function.ram' } },
        },
        {
          name: 'meta.function.devanagari.ram',
          match: `(?:क्रिया)(?:\\s+)([${DEVANAGARI}_][${DEVANAGARI}0-9_]*)`,
          captures: { '1': { name: 'entity.name.function.ram' } },
        },
        {
          name: 'meta.struct.ram',
          match: `\\b(?:struct|rachana|racanā|enum|varga|trait|lakshana|lakṣaṇa|impl|anushthana|anuṣṭhāna)\\b(?:\\s+)([A-Za-z_][A-Za-z0-9_]*)`,
          captures: { '1': { name: 'entity.name.type.ram' } },
        },
        {
          name: 'meta.struct.devanagari.ram',
          match: `(?:रचना|वर्ग|लक्षण|अनुष्ठान)(?:\\s+)([${DEVANAGARI}_][${DEVANAGARI}0-9_]*)`,
          captures: { '1': { name: 'entity.name.type.ram' } },
        },
      ],
    },
    functions: {
      patterns: [
        {
          match: '(?<![A-Za-z0-9_])([A-Za-z_][A-Za-z0-9_]*)\\s*(?=\\()',
          captures: { '1': { name: 'entity.name.function.call.ram' } },
        },
      ],
    },
    operators: {
      name: 'keyword.operator.ram',
      match: '->|=>|\\.\\.|==|!=|<=|>=|&&|\\|\\||\\+=|-=|\\*=|/=|%=|[+\\-*/%<>=!|&?]',
    },
    punctuation: {
      name: 'punctuation.ram',
      match: '[\\[\\]{}()\\.,;:]',
    },
  },
};
