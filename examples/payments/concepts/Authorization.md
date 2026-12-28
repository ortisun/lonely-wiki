---
title: Authorization
tags: [cards, online]
part-of: "[[Home]]"
depends-on: "[[Issuer]]"
---
The [[Issuer]] says yes or no to a payment while the buyer waits. No money moves yet: a yes only holds the amount, until the [[Clearing]] confirms it.

![[diagrams/authorization.bpmn]]

The same process, told one answer at a time over the drawing above:

![[diagrams/authorization-told.lcl]]

## What is checked

1. The card exists and is not blocked.
2. The amount fits the limit.
3. The payment looks like the buyer. The [[Fraud score]] is one input of this.

The choice of who retries is in [[One retry, by the acquirer]].
