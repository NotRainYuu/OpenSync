/** 密码、证件号、银行卡号。这些不留在记忆和资料库里 */
export const secretish = (s: string) =>
  /(?:\d[\s-]?){13,}/.test(s) || /(密码|口令|证件|身份证|护照|银行卡|信用卡|卡号|安全码|\bcvv\b|\bpin\b|password|passcode|passport|card|social security|\bssn\b|\bid (?=number)|security code|driver['’]?s licen[cs]e)\s*(号码?|no\.?|number)?\s*(是|为|is|[:：=])?\s*(?=[\w@#$%!*.-]*\d)[\w@#$%!*.-]{4,}/i.test(s)
