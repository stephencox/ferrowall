// Keys for a list's items (a table's rows): each from an identity in the data, kept unique
// in its list. An identity seen before (two feed items alike, a lease listed twice) gets
// `#2`, `#3` and so on, in the order the items come, so the same answer keys them the same.

/** A keyer for one list: each call gives the identity, unique among the keys it gave. */
export function keyer(): (identity: string) => string {
  const used = new Set<string>();
  return (identity) => {
    let key = identity;
    for (let seen = 2; used.has(key); seen += 1) key = `${identity}#${seen}`;
    used.add(key);
    return key;
  };
}
