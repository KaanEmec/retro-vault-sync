// How the choices of software are grouped. What a target can do is decided by its rule file.

import type { ExportTarget } from '../../lib/types'

export interface Product {
  product: string
  name: string
  runsOn: string[]
  /** Somebody used at least one variant on the real thing. */
  tried: boolean
}

/** One entry for all variants of a product, the tried ones first. */
export function products(targets: ExportTarget[]): Product[] {
  const byProduct = new Map<string, Product>()
  for (const { product, productName, runsOn, tried } of targets) {
    const known = byProduct.get(product)
    byProduct.set(product, {
      product,
      name: productName,
      runsOn: [...new Set([...(known?.runsOn ?? []), ...runsOn])],
      tried: Boolean(known?.tried || tried),
    })
  }
  const all = [...byProduct.values()]
  return [...all.filter(({ tried }) => tried), ...all.filter(({ tried }) => !tried)]
}

/** `Linux` for `ES-DE on Linux`. */
export function platformName({ name, productName }: ExportTarget): string {
  return name.startsWith(`${productName} `)
    ? name.slice(productName.length).replace(/^ (on )?/, '')
    : name
}
