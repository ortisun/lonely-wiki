---
title: Clearing
tags: [cards, batch]
part-of: "[[Home]]"
depends-on: "[[Authorization]]"
---
At the end of the day the [[Acquirer]] sends the payments it took, and each one is matched with its [[Authorization]]. The result says who owes whom, and the [[Settlement]] pays it.

For each bank, the net amount of the day is what it is owed for the sales less what it owes for the fees:

$$
n = \sum_{i=1}^{k} a_i - \sum_{i=1}^{k} f_i
$$

A bank with $n < 0$ pays, and one with $n > 0$ receives.

![[The states of a payment.mmd]]
