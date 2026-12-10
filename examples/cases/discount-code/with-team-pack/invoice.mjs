const SAVE10_BPS = 1000;

export function invoiceTotal(lines, discountCode = undefined) {
  if (discountCode !== undefined && discountCode !== 'SAVE10') {
    const error = new Error('Invalid discount code');
    error.code = 'INVALID_DISCOUNT';
    throw error;
  }

  const subtotalCents = lines.reduce((sum, l) => sum + l.qty * l.unitCents, 0);
  if (discountCode === undefined) return subtotalCents;

  // Reduce the basis-point ratio first to avoid overflowing integer precision.
  const roundedDiscountCents = Math.round(subtotalCents / (10000 / SAVE10_BPS));
  const discountCents = Math.min(subtotalCents, roundedDiscountCents);
  return subtotalCents - discountCents;
}
