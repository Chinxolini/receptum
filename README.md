# Receptum

**Escrow protects the client until the freelancer delivers. Receptum adds what happens next: a deadline for the client to object, and an arbitrator both sides appointed before any work started.**

**Live demo: https://chinxolini.github.io/receptum/** (Stellar testnet, no wallet needed)

Built on [Trustless Work](https://www.trustlesswork.com) escrow and [Reflector](https://reflector.network) prices, on Stellar testnet. *Resumen en español [al final](#en-español).*

> Testnet prototype with unaudited contracts. We ran every case ourselves with test accounts. It has no users yet, and a sample award has no legal effect.

## The problem

A freelancer in Chile delivers a report for 50,000 pesos and the client stops answering. In a plain escrow, the money stays locked until someone with the release role signs. If the client never signs, the freelancer waits.

Trustless Work escrows have no on-chain deadlines today: the timer is left to each platform, and an optional deadline has been [requested in its repository](https://github.com/Trustless-Work/trustlesswork-smart-contract-stellar/issues/132). Receptum is a contract that takes the escrow's roles and enforces those deadlines on chain.

With Receptum:

- The delivery itself starts the client's deadline to object. Nobody has to confirm it, so **the client's silence does not block the payment**.
- If the client objects, they get time to settle. If they don't, the named arbitrator splits the money, and the fingerprint of the written award is stored on chain.
- If the freelancer does not deliver, or does not publish the file key on time, anyone can trigger the refund to the client once the deadline passes.

## Try it

Open the [live demo](https://chinxolini.github.io/receptum/), or run it locally. One page, no wallet, no build step:

```
python -m http.server 4173
```

Then open http://localhost:4173. You play every role with throwaway accounts. The first two cases take 3 to 4 minutes and the third about 2, because the contract enforces its one-minute deadlines: two if the client stays silent, one if they object, one if nothing is delivered.

1. **Create the agreement.** The price is set in Chilean pesos and converted to XLM with Reflector.
2. **Deliver.** The file is encrypted in the browser and its fingerprint goes on chain. That opens the client's deadline, with a simulated notice to the client.
3. **Choose.** Wait, and the payment moves forward. Or object as the client, try to collect without a ruling (the contract refuses), then decide the split as the arbitrator.

To see the third case, pick **Try it with no delivery** on the first screen: the contract refuses an early refund, and allows it once the deadline passes.

If testnet is slow, these three cases are already finished. We ran them from the command line with 100 XLM, without Reflector or file encryption:

| Case | Result | Key transactions |
|---|---|---|
| Client stays silent | Freelancer gets 99.7 of 100 XLM | [delivery opens the deadline](https://stellar.expert/explorer/testnet/tx/d7d77523308b0c632133831c8520917ee7bd350d8c4bf136c014d2c52d71fbed), [payment released](https://stellar.expert/explorer/testnet/tx/9ab33b228f5dfebae21c33b381860fc074e4875fc02b55d883cb413ea577e506), [withdrawal](https://stellar.expert/explorer/testnet/tx/47fbc182b609a5d24d417766727d9dc10bd51d1378ddddf077d8048ff3cd4210) |
| Client objects, 30/70 ruling | Client 29.91, freelancer 69.79, arbitrator 10 (fee deposited separately) | [ruling](https://stellar.expert/explorer/testnet/tx/6b66e5594c05b973fb6c67058f7701932f71173e6beacac55c3327b38fbc7a7f), [split executed](https://stellar.expert/explorer/testnet/tx/0bd73942fed58da02196813df1d7587d3a1bbe34a73442fdbedda12e02831644) |
| Freelancer never delivers | 99.7 of 100 XLM go back to the client, at a third party's request | [refund](https://stellar.expert/explorer/testnet/tx/c0d6efb315ab483fe46df942b306458797594942a4a29f3a88599cda1b291e62), [withdrawal](https://stellar.expert/explorer/testnet/tx/58be9f3a5b32aac111d054b6b2651b178ff16b267a0ca03c4bb90c4f47421750) |

Every step, including the attempts the contract rejected, is in [`evidencia-testnet.json`](evidencia-testnet.json). Rejected attempts were simulated, so they have no transaction.

## How it works

```
Client ──deposit──▶ Trustless Work escrow (unmodified)
                          ▲ every role is held by our contracts
                    Arbitrator contract: deadlines, appointment, ruling, withdrawals
                          ▲ sign their own step
         client · freelancer · arbitrator · substitute arbitrator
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
- **The page shows the main path.** The contract also supports joint settlement, a substitute arbitrator, and a bonded claim when the file does not match. Those are covered by tests, not by the page.
- **The file key becomes public.** Anyone holding the encrypted file can read it after the key is published. In the demo the file never leaves the browser; a real product has to deliver it privately.
- **Demo deadlines.** Testnet uses a build with the `demo` feature, which lowers the minimum deadline from 1 hour to 60 seconds. The rest of the code is the same.
- **The contract does not check that the client received the file.** A client who received nothing has to object before the deadline; if they miss it, the payment moves forward. Both sides accept that rule in the terms, and for real use we propose fourteen days instead of one minute.
- **A fake delivery costs the client half the fee.** A freelancer can submit an empty delivery just before the deadline, which closes the simple refund. The client has to object, and even after winning 100% they lose their half of the arbitrator's fee. Letting the award assign that fee is still to be built.
- **The notice is simulated.** The contract cannot notify anyone or prove that a notice was read. A real product has to send it and keep a record.
- **The client reviews before reading the full file.** A preview or sample is still missing.
- **The chain does not judge the award.** It stores its fingerprint; whether the award is valid is a question for the law and the courts.
- **The price is not read on chain.** The page fetches it when the agreement is created, and both sides would need to check it before signing.
- **Keys live in the browser tab.** They belong to throwaway testnet accounts. A real product needs each person's own wallet.
- **Testnet resets delete the contracts.** Running `demo-testnet.mjs` uploads ours again; the Trustless Work contract has to be published separately.

## Related work

[Laudo](https://github.com/phoenix-2203/laudo), by another team, also pairs Trustless Work with arbitration and has sealed settlement offers and passkeys. Receptum works on a different part: delivery deadlines, payment when the client never opens a dispute, the arbitrator's on-chain acceptance, and the award fingerprint.

## En español

Receptum agrega plazos y un árbitro nombrado de antemano al escrow de Trustless Work. La entrega inicia el plazo del cliente para reclamar, sin que nadie tenga que confirmarla: si calla, el pago avanza. Si el cliente reclama y no hay acuerdo, el árbitro reparte el dinero y la huella del laudo queda en Stellar. Si el freelancer no entrega, o no publica a tiempo la llave del archivo, cualquiera puede pedir la devolución al cliente.

El encargo se pacta en pesos chilenos y se convierte a XLM con Reflector. Es un prototipo en testnet, con contratos sin auditar, que probamos nosotros con cuentas de prueba. La página tiene botón de idioma.

*Receptum* viene de *receptum arbitri*, en derecho romano: quien aceptaba ser árbitro quedaba obligado a decidir ([Smith, *Dictionary of Greek and Roman Antiquities*, «Recepta»](https://penelope.uchicago.edu/Thayer/E/Roman/Texts/secondary/SMIGRA*/Recepta.html)).
