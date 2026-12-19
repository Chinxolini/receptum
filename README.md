# Receptum

**Buy and sell between strangers without paying blind. The buyer deposits before meeting; a contract holds the money and already knows what to do if someone disappears.**

**Live demo: https://chinxolini.github.io/receptum/** (Stellar testnet, no wallet needed)

Built on [Trustless Work](https://www.trustlesswork.com) escrow and [Reflector](https://reflector.network) prices, on Stellar testnet. Apache 2.0. *Resumen en español [al final](#en-español).*

> Testnet prototype with unaudited contracts. We ran every case ourselves with test accounts. It has no users yet, a sample award has no legal effect, and it is not affiliated with Meta or Facebook.

## The problem

Someone in Chile sells a used bicycle for 50,000 pesos on Facebook Marketplace. One side has to go first. If the buyer transfers before meeting, the seller can vanish. If the seller hands it over first, the buyer can vanish. Nobody holds the money in between.

A plain escrow fixes half of that: the money waits, but it stays locked until someone with the release role signs. If the other side stops answering, it waits forever. Trustless Work escrows have no on-chain deadlines today: the timer is left to each platform, and an optional deadline has been [requested in its repository](https://github.com/Trustless-Work/trustlesswork-smart-contract-stellar/issues/132).

Receptum is a contract that takes every role of a Trustless Work escrow and adds the rules for silence:

- **The seller never shows up:** once the deadline passes, anyone can trigger the refund, and the money can only go to the buyer.
- **The seller hands over and the buyer goes quiet:** marking the handover starts the buyer's deadline to object. Nobody has to confirm it, so silence does not block the payment.
- **The buyer confirms:** the payment goes out without waiting for the deadline.
- **The buyer does not pay:** it cannot happen, because the price is deposited before they meet.

Today it protects the person who is classically scammed: the one who pays for something that never arrives. The harder case, where the seller says the item was handed over and the buyer says it never arrived, needs an arbitrator. The contract already supports it (objection, time to settle, a ruling whose fingerprint is stored on chain) and it is covered by tests, but the page leaves it for the next stage, together with a seller bond and a ruling that charges the arbitrator's cost to the loser.

Receptum charges nothing while nobody objects. The idea is to charge only when an arbitrator steps in.

## What it adds to the ecosystem

- **A reusable rule, not only an app.** Deadlines, refund on expiry and pull payouts sit in one contract in front of an unmodified Trustless Work escrow. Any team building on that escrow (rental deposits, freelance work, second-hand sales) could use the same pattern instead of running the timer on its own server.
- **Edge cases already found and tested.** 68 tests cover frozen accounts, overfunding, actions at the exact deadline, a substitute arbitrator and a fake delivery.
- **An honest map of what is missing.** The [Limits](#limits) section says what a contract cannot do here, starting with the lack of a Chilean peso on-ramp.

The contract speaks of *client* and *provider*; in a sale they are the buyer and the seller.

## Try it

Open the [live demo](https://chinxolini.github.io/receptum/), or run it locally. One page, no wallet, no build step:

```
python -m http.server 4173
```

Then open http://localhost:4173. You play every role with throwaway accounts. A sale takes 2 to 4 minutes, because the contract enforces its one-minute deadlines.

1. **Start the sale.** The price is set in Chilean pesos and converted to XLM with Reflector. The buyer deposits.
2. **Mark the handover.** The seller's receipt is encrypted in the browser and its fingerprint goes on chain. That opens the buyer's deadline, with a simulated notice to the buyer.
3. **Choose.** Confirm as the buyer and the seller collects. Or wait, and the payment moves forward anyway.

To see the refund, pick **Try it when the seller never shows up** on the first screen: the contract refuses an early refund, and allows it once the deadline passes.

If testnet is slow, these three cases are already finished. We ran them from the command line with 100 XLM, without Reflector or encryption:

| Case | Result | Key transactions |
|---|---|---|
| Buyer stays silent | Seller gets 99.7 of 100 XLM | [delivery opens the deadline](https://stellar.expert/explorer/testnet/tx/d7d77523308b0c632133831c8520917ee7bd350d8c4bf136c014d2c52d71fbed), [payment released](https://stellar.expert/explorer/testnet/tx/9ab33b228f5dfebae21c33b381860fc074e4875fc02b55d883cb413ea577e506), [withdrawal](https://stellar.expert/explorer/testnet/tx/47fbc182b609a5d24d417766727d9dc10bd51d1378ddddf077d8048ff3cd4210) |
| Buyer objects, 30/70 ruling | Buyer 29.91, seller 69.79, arbitrator 10 (fee deposited separately) | [ruling](https://stellar.expert/explorer/testnet/tx/6b66e5594c05b973fb6c67058f7701932f71173e6beacac55c3327b38fbc7a7f), [split executed](https://stellar.expert/explorer/testnet/tx/0bd73942fed58da02196813df1d7587d3a1bbe34a73442fdbedda12e02831644) |
| Seller never hands over | 99.7 of 100 XLM go back to the buyer, at a third party's request | [refund](https://stellar.expert/explorer/testnet/tx/c0d6efb315ab483fe46df942b306458797594942a4a29f3a88599cda1b291e62), [withdrawal](https://stellar.expert/explorer/testnet/tx/58be9f3a5b32aac111d054b6b2651b178ff16b267a0ca03c4bb90c4f47421750) |

Every step, including the attempts the contract rejected, is in [`evidencia-testnet.json`](evidencia-testnet.json). Rejected attempts were simulated, so they have no transaction. The full log of tests, runs and decisions (in Spanish) is in [`docs/BITACORA.md`](docs/BITACORA.md).

## How it works

```
Buyer ───deposit──▶ Trustless Work escrow (unmodified)
                          ▲ every role is held by our contracts
                    Arbitrator contract: deadlines, appointment, ruling, withdrawals
                          ▲ sign their own step
         buyer · seller · arbitrator · substitute arbitrator
```

| Piece | What it does |
|---|---|
| **Trustless Work** | Holds the money. Its contract is deployed unmodified and deducts its 0.3% fee on every payout and refund. Here that fee goes to a test account. |
| **Receptum contracts** | Hold every escrow role. Money only moves through an expired deadline, a settlement signed by both sides, or a ruling. They enforce one deadline per state, the arbitrator's acceptance before the agreement becomes active, the arbitrator's prepaid fee, and the payout that matches the ruling. |
| **Reflector** | The page reads CLP and XLM from the mainnet oracle, without signing anything. The result sets the escrow amount, and the rate and time go into the terms whose hash is stored in the contract. If Reflector does not answer, the page uses a saved price and says so. |

State machine, security notes and known risks (in Spanish): [`contract/README.md`](contract/README.md).

## Tests

`cargo test` runs 68 tests against the Trustless Work contract, which we do not redistribute because its repository has no license. Setup is in the [contract README](contract/README.md).

To run the three cases from the command line, use [`contract/demo-testnet.mjs`](contract/demo-testnet.mjs).

## Limits

- **For two parties and a simple timeout, Stellar already has claimable balances.** Receptum is for cases that need more: an encrypted delivery, an objection window, a split decided by an arbitrator, and payouts each side withdraws.
- **No Chilean peso on-ramp.** The price is quoted in pesos, but the escrow holds testnet XLM. We found no verified way for an ordinary Chilean to move pesos in and out of Stellar without an exchange.
- **The page shows the cases without a dispute.** The contract also supports the buyer's objection, joint settlement, an arbitrator's ruling, a substitute arbitrator, and a bonded claim when the receipt does not match. Those are covered by tests and by the script run below, not by the page.
- **The file key becomes public.** Anyone holding the encrypted file can read it after the key is published. In the demo the file never leaves the browser; a real product has to deliver it privately.
- **Demo deadlines.** Testnet uses a build with the `demo` feature, which lowers the minimum deadline from 1 hour to 60 seconds. The rest of the code is the same.
- **The contract does not know whether the item changed hands.** It only knows who said what and when. A buyer who received nothing has to object before the deadline; if they miss it, the payment moves forward. Both sides accept that rule in the terms, and a real sale needs hours or days instead of one minute.
- **A fake handover costs the buyer half the fee.** A seller can mark a handover that never happened, which closes the simple refund. The buyer has to object, and even after winning 100% they lose their half of the arbitrator's fee. Letting the award charge that fee to the loser is still to be built.
- **The fee deposit is too heavy for very small sales.** Both sides deposit half of the arbitrator's fee up front.
- **No fee of its own.** The only fee is the 0.3% taken by Trustless Work; the contract requires the escrow's platform fee to be zero.
- **The notice is simulated.** The contract cannot notify anyone or prove that a notice was read. A real product has to send it and keep a record.
- **The chain does not judge the award.** It stores its fingerprint; whether the award is valid is a question for the law and the courts.
- **The price is not read on chain.** The page fetches it when the agreement is created, and both sides would need to check it before signing.
- **Keys live in the browser tab.** They belong to throwaway testnet accounts. A real product needs each person's own wallet.
- **Testnet resets delete the contracts.** Running `demo-testnet.mjs` uploads ours again; the Trustless Work contract has to be published separately.

## Related work

[Laudo](https://github.com/phoenix-2203/laudo), by another team, also pairs Trustless Work with arbitration and has sealed settlement offers and passkeys. Receptum works on a different part: handover deadlines, payment when the buyer never opens a dispute, the arbitrator's on-chain acceptance, and the award fingerprint.

## En español

Receptum sirve para comprar y vender entre desconocidos, por ejemplo por Marketplace, sin transferir a ciegas. Agrega plazos y un árbitro nombrado de antemano al escrow de Trustless Work. El comprador deposita antes de juntarse. Cuando el vendedor marca la entrega empieza el plazo del comprador para reclamar, sin que nadie tenga que confirmarla: si calla, el pago avanza; si confirma, sale de inmediato. Si el vendedor no aparece, cualquiera puede pedir la devolución al comprador. El caso en disputa (el vendedor dice que entregó y el comprador dice que no recibió) lo decide un árbitro: el contrato ya lo permite y está probado, pero la página lo deja para la próxima etapa. Receptum no cobra mientras nadie reclama. Bitácora de pruebas y decisiones: [`docs/BITACORA.md`](docs/BITACORA.md).

El precio se pacta en pesos chilenos y se convierte a XLM con Reflector. Es un prototipo en testnet, con contratos sin auditar, que probamos nosotros con cuentas de prueba. La página tiene botón de idioma.

*Receptum* viene de *receptum arbitri*, en derecho romano: quien aceptaba ser árbitro quedaba obligado a decidir ([Smith, *Dictionary of Greek and Roman Antiquities*, «Recepta»](https://penelope.uchicago.edu/Thayer/E/Roman/Texts/secondary/SMIGRA*/Recepta.html)).
