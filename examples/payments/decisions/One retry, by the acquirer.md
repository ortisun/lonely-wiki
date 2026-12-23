---
title: One retry, by the acquirer
tags: [decisions]
decides: "[[Authorization]]"
---
When an answer is lost, the [[Acquirer]] asks once more with the same number, and the shop never retries by itself.

**Why.** Two parts that retry can charge the buyer twice. With one number and one part that retries, the [[Issuer]] recognizes the second request.

The request carries the number that makes the second one recognizable[^number]:

```json
{
  "idempotency_key": "9f1c2e4a-shop-17-order-4411",
  "amount": 12990,
  "currency": "BRL",
  "retry": true
}
```

## Before this is in use

- [x] The acquirer keeps the number for a day
- [x] The issuer answers the second request with the first answer
- [ ] The shop removes its own retry

[^number]: The shop makes the number, once for each order. The same number with another amount is refused.
