// Implementacao de REFERENCIA do contrato (docs/plans/01-contrato-mcp.md).
// Dono: orquestrador. Agentes de linguagem NAO editam este arquivo.
// O harness usa isto para calcular o resultado esperado a partir do seed.

export const STOPWORDS = new Set([
  "a", "an", "and", "are", "as", "at", "be", "by", "for", "from", "how", "in",
  "is", "it", "of", "on", "or", "the", "to", "with", "what", "do", "does", "can", "my", "i",
]);

export const EMBED_DIMS = 256;

/** Tokenizer do contrato: ASCII lowercase, separa em tudo que nao for [a-z0-9],
 *  descarta tokens com < 2 chars e stopwords. Ordem preservada, duplicatas mantidas. */
export function tokenize(text) {
  const out = [];
  for (const raw of String(text).toLowerCase().split(/[^a-z0-9]+/)) {
    if (raw.length < 2) continue;
    if (STOPWORDS.has(raw)) continue;
    out.push(raw);
  }
  return out;
}

/** FNV-1a 32 bits sobre os bytes ASCII do token. */
export function fnv1a32(token) {
  let h = 0x811c9dc5;
  for (let i = 0; i < token.length; i++) {
    h ^= token.charCodeAt(i) & 0xff;
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h >>> 0;
}

/** Embedder de hashing: vetor de inteiros (contagens com sinal), 256 dims. */
export function hashEmbed(text) {
  const v = new Array(EMBED_DIMS).fill(0);
  for (const t of tokenize(text)) {
    const h = fnv1a32(t);
    const idx = h % EMBED_DIMS;
    const sign = (h >>> 31) === 1 ? -1 : 1;
    v[idx] += sign;
  }
  return v;
}

export function cosine(a, b) {
  let dot = 0, na = 0, nb = 0;
  for (let i = 0; i < a.length; i++) {
    dot += a[i] * b[i];
    na += a[i] * a[i];
    nb += b[i] * b[i];
  }
  if (na === 0 || nb === 0) return 0;
  return dot / (Math.sqrt(na) * Math.sqrt(nb));
}

export function snippet(text) {
  return text.length <= 160 ? text : text.slice(0, 160);
}

export function searchKnowledgeLocal(docs, query, topK = 5) {
  const q = hashEmbed(query);
  const scored = docs.map((d) => ({
    id: d.id,
    title: d.title,
    category: d.category,
    score: cosine(q, hashEmbed(`${d.title} ${d.text}`)),
    snippet: snippet(d.text),
  }));
  scored.sort((x, y) => (y.score - x.score) || (x.id < y.id ? -1 : x.id > y.id ? 1 : 0));
  return scored.slice(0, topK);
}

export function productHaystack(p) {
  return `${p.name} ${p.description} ${p.tags.join(" ")} ${p.category}`.toLowerCase();
}

export function summary(p) {
  return {
    id: p.id, name: p.name, category: p.category, price_cents: p.price_cents,
    currency: p.currency, stock: p.stock, rating: p.rating,
  };
}

export function searchProducts(products, args = {}) {
  const limit = args.limit ?? 10;
  const tokens = args.query ? tokenize(args.query) : [];
  const matched = products.filter((p) => {
    if (args.category && p.category !== args.category) return false;
    if (args.min_price_cents != null && p.price_cents < args.min_price_cents) return false;
    if (args.max_price_cents != null && p.price_cents > args.max_price_cents) return false;
    if (args.in_stock_only && p.stock <= 0) return false;
    if (tokens.length) {
      const hay = productHaystack(p);
      if (!tokens.every((t) => hay.includes(t))) return false;
    }
    return true;
  });
  matched.sort((a, b) => (a.price_cents - b.price_cents) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
  return { items: matched.slice(0, limit).map(summary), total_matched: matched.length };
}

// ---- price_simulation: inteiro puro, splitmix64 (BigInt para 64 bits exatos) ----
const MASK = (1n << 64n) - 1n;

export function priceSimulation(priceCents, iterations, seed) {
  let state = BigInt(seed) & MASK;
  const next = () => {
    state = (state + 0x9E3779B97F4A7C15n) & MASK;
    let z = state;
    z = ((z ^ (z >> 30n)) * 0xBF58476D1CE4E5B9n) & MASK;
    z = ((z ^ (z >> 27n)) * 0x94D049BB133111EBn) & MASK;
    return z ^ (z >> 31n);
  };
  const price = BigInt(priceCents);
  let total = 0n, min = null, max = null, checksum = 0n;
  for (let i = 0; i < iterations; i++) {
    const r = next();
    const discountBps = r % 3001n;
    const units = ((r >> 32n) % 100n) + 1n;
    const unitPrice = (price * (10000n - discountBps)) / 10000n;
    const revenue = unitPrice * units;
    total += revenue;
    if (min === null || revenue < min) min = revenue;
    if (max === null || revenue > max) max = revenue;
    checksum ^= r;
  }
  return {
    iterations,
    seed: Number(seed),
    total_revenue_cents: Number(total),
    mean_revenue_cents: Number(total / BigInt(iterations)),
    min_revenue_cents: Number(min),
    max_revenue_cents: Number(max),
    checksum: checksum.toString(16).padStart(16, "0"),
  };
}
