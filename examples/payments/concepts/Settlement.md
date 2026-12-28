---
title: Settlement
tags: [cards, batch]
part-of: "[[Home]]"
depends-on: "[[Clearing]]"
---
The banks pay each other the net amounts that the [[Clearing]] found. After this the [[Acquirer]] pays the shop.

```mermaid
sequenceDiagram
  participant I as Issuer
  participant N as Card network
  participant A as Acquirer
  participant S as Shop
  I->>N: pays the net amount
  N->>A: pays the net amount
  A->>S: pays the sales, less the fee
```
