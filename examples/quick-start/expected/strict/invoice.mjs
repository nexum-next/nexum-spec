export function invoiceTotal(lines, discountCode) {
  const subtotal = lines.reduce((sum, l) => sum + l.qty * l.unitCents, 0);
  if (discountCode !== 'SAVE10' || !Number.isSafeInteger(subtotal) || subtotal <= 0) {
    return subtotal;
  }

  // Round the 90% payable amount once, with exact half cents rounded up.
  return Number((BigInt(subtotal) * 9n + 5n) / 10n);
}
