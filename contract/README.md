# Contrato Árbitro v0.6 sobre un escrow de Trustless Work

Prototipo sin auditar. Máquina de estados con un plazo por estado.
v0.6 (17-12-2026): la entrega abre la revisión directamente. Se quitaron `ack`, el estado Entregado y el plazo de acuse.
Código propio. El escrow de Trustless Work NO se incluye porque su repo no tiene licencia.

Para correr las pruebas: clonar github.com/Trustless-Work/trustlesswork-smart-contract-stellar
(rama single-release-develop, commit ec41825) en `tw/`, en la raíz de este repositorio (junto a `contract/`), compilarlo con `stellar contract build` y luego `cargo test`.
Wasm: `stellar contract build` compila el Árbitro; `stellar contract build --features mandatario`, el Mandatario.
No está pensado para producción.

## Testnet (17-12-2026)

La feature `demo` baja la duración mínima de 1 h a 60 s para mostrar un caso completo en minutos; el resto del
código es igual y sus 68 pruebas pasan. `node demo-testnet.mjs <silencio|laudo|reembolso> <arbitro-demo.wasm> <mandatario.wasm>`
sube los contratos y corre un caso completo. Resultados con enlaces en `../evidencia-testnet.json`; la página está en
la raíz del repositorio. Nosotros jugamos todos los roles. Si testnet se reinicia, hay que volver a subir los wasm.

## Disposición exigida (la verifica `activate`)

El constructor despliega el Mandatario (hash `mandatario_wasm` en `Cfg`), así que su código y su jefe quedan fijos.
`activate` exige: escrow con el código `escrow_wasm`; approver = service_provider = platform = Mandatario;
release_signer = dispute_resolver = receiver = Árbitro; `platform_fee = 0`; hitos con status no vacío;
saldo de TW >= monto; `amount` y la huella de los hitos (`milestones_hash`: sha256 del XDR de las
descripciones) iguales a los fijados en `Cfg`; token de TW = `Cfg.token`. Ningún humano tiene rol en TW. TW cobra 0,3 %: de 10.000 llegan 9.970.

## Pagos pull

Todo lo que sale de TW entra al Árbitro (release al receiver o resolve_dispute con reparto a sí mismo), que acredita
saldos; cada uno retira con `withdraw(quien)`. Una cuenta congelada o sin trustline no bloquea a las demás.
Si la vía normal (aprobar hito + release) no está disponible, `execute` usa la vía de disputa. El excedente sobre el
monto pactado se barre con `withdraw_remaining_funds` y se acredita al cliente; `sweep()` hace lo mismo con lo que
llegue después de terminar. r3 con la llave ya revelada (reclamo de integridad sin laudo) paga al proveedor y
devuelve la fianza: el reclamante no probó. Fianza mínima `min_bond`; vuelve al cliente solo si el laudo le da al menos `bond_return_bps`.
Laudo con parte al proveedor sin K revelada (vía objeción): el proveedor puede revelar K dentro de `reveal_grace`
desde el laudo; si no, todo va al cliente. `sweep()` también rescata fondos que lleguen a un TW intacto tras un r1
(disputa + resolución). Duraciones entre 1 h (60 s con `demo`) y 365 d; el constructor rechaza roles repetidos (incluye tw_fee y el
propio contrato).

## Estados

```
Creado ─accept_appointment(árbitro, sustituto) + deposit_fees(cliente, proveedor) + activate()→ Fondeado
Creado: plazo de activación                                                    | vence → refund r1
Fondeado ─commit_delivery(root, H(K)) antes de T_entrega (desde activate)→ EnRevisión (14 d) | vence → refund r1
EnRevisión ─approve_early→ LlaveRequerida (7 d) | object(ítems)→ Negociación (5 d) | vence → LlaveRequerida
LlaveRequerida ─reveal_key(K), solo sha256(K)=H(K)→ Integridad (72 h)           | vence → refund r2
Integridad ─vence→ execute() (cualquiera) → Pagado | integrity_claim(bloque, fianza)→ Arbitraje
Negociación ─settle(bps) con ambas firmas→ Pagado                               | vence → Arbitraje (30 d)
Arbitraje ─rule(árbitro)→ Laudado (21 d)  | vence → Sustituto (30 d): rule(sustituto) | vence → refund r3 (al proveedor si K ya se reveló)
Laudado ─finalize() tras 21 d, o antes si desistieron las partes con resultado adverso→ Pagado
```
Las transiciones por vencimiento se aplican al leer (`load`), cada plazo nuevo parte del anterior.
El honorario se paga al árbitro que falla; en cualquier otro final, cada parte lo retira con `withdraw_fees`.

## Pruebas (`cargo test`, 68 de 68 en verde, 2026-12-17)

Autorización estricta tras el montaje: cada firma se simula explícitamente.

- Caminos felices: h1 silencio→revelar→execute; h2 aprobación anticipada; h3 la entrega abre la revisión sin acuse; h4 settle 50/50;
  h5 laudo y finalize tras 21 d (honorario al árbitro); h6 desistimiento del perdedor; h7 laudo mixto exige ambos
  desistimientos; h8 el sustituto toma el caso; h9/h10 reclamo de integridad acogido/rechazado (fianza).
- Reembolsos: r1 sin entrega (borde), r1b nunca activado, r1c entrega sin llave y cliente en silencio (borde), r2 sin llave (borde),
  r3 sustituto ausente (borde), r3b reclamo de integridad sin laudo: al proveedor, fianza al cliente, r4 refund rechazado en otros estados.
- Bordes t<plazo / t>=plazo: b1 objeción, b2 execute e integrity_claim, b3 settle, b4 ventana del árbitro, b5 gracia de la llave.
- Entrega y llave: d1 entrega única, d2 commit exige proveedor y fondeo, d3 solo el cliente objeta o aprueba, d4 costo de una entrega falsa,
  k1 llave errada falla, k2 llave antes de tiempo falla, k3 una disputa en TW no bloquea reveal_key ni el pago.
- Firmas: s1 settle exige ambas, s2 settle devuelve honorarios, s3 rule exige firma y reparto válido, s4 no hay rule sin disputa.
- Honorario y activación: f1 devolución sin disputa, f2 retiro en Creado bloquea activar, f3 nombramiento solo antes
  de fondear, f4 rechaza platform_fee≠0, f5 no se activa tras su plazo; f6 la entrega cuenta desde la activación; f7 el constructor
  rechaza duraciones y fianza mínima inválidas; w1 retiro pull; m1 el Mandatario solo obedece al Árbitro.
- Revisión independiente (src/test/audit.rs, comportamiento corregido): a1 polvo previo tolerado y devuelto;
  a2 hito con status vacío rechazado; a3/a3b sobrefondeo durante y después; a4/a4b una cuenta congelada no bloquea
  a la otra; a5/a5b/a5c Mandatario impostor o escrow con otro código no activan, Mandatario desplegado por el Árbitro;
  a6 fianza mínima y r3 tras revelar la llave.
- Revisión independiente 2 (src/test/review2.rs): rv1 rescate de fondeo tardío tras r1; rv2/rv2b monto e hitos
  fijados; rv3/rv3b tw_fee congelada (riesgo documentado); rv4/rv4b/rv4c laudo sin K; rv5/rv5b umbral de la fianza
  y contabilidad; rv5c roles superpuestos.
- Revisión independiente 3 (src/test/review3.rs): rv3_1..rv3_5 montos de 18 decimales con excedente
  (refund, settle, finalize sin desborde; reparto en I256) y bond_return_bps = 0 rechazado.

## Riesgos conocidos

- El contrato no comprueba que el cliente recibió el archivo. Si no lo recibió y no objeta en el plazo, el pago avanza. Mitigación:
  plazo razonable (se proponen 14 días), regla aceptada en las condiciones y aviso fuera de la cadena con constancia.
- Entrega falsa: el freelancer puede enviar una huella cualquiera justo antes del plazo y cerrar la devolución simple. El cliente debe
  objetar; aunque gane el 100 %, pierde su mitad del honorario (d4). Por decidir: que el laudo asigne el honorario.
- Cuenta `tw_fee` congelada o sin trustline: TW cobra siempre el 0,3 % a esa cuenta, así que toda salida
  (execute, refund, settle, finalize, sweep) revierte mientras dure. No hay ruta alternativa sin cambiar TW (rv3).
- Los hashes `escrow_wasm` y `mandatario_wasm` los fija quien despliega; las partes deben verificarlos.
- Escrow fondeado con roles erróneos: `activate` lo rechaza, pero nuestro Mandatario no puede sacar esos fondos.
- Vía objeción → laudo: no hay ventana de integridad tras revelar K en Laudado. El árbitro debe verificar fuera
  de la cadena que sha256(K) = H(K) y la integridad de los bloques antes de fallar con parte al proveedor.
- Falla G residual: un `reveal_key` que entra justo al vencer su plazo falla y deja K expuesta.

TTL: cada llamada extiende la instancia del Árbitro y del Mandatario al máximo de la red; el escrow de TW solo
extiende su entrada al escribir. Un caso inactivo por meses puede requerir restaurar entradas archivadas.
