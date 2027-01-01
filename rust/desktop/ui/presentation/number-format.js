// Exact integer wire strings must never be converted to JavaScript Number.
export const numericText=value=>typeof value==='string'&&/^-?\d+$/.test(value)?BigInt(value).toLocaleString():Number.isFinite(value)?value.toLocaleString(undefined,{maximumFractionDigits:4}):'—';
