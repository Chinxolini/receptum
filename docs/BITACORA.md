# Bitácora de pruebas y decisiones

Registro de lo que se probó, con qué resultado, y de las decisiones que cambiaron el rumbo. Todo ocurrió en la red de
pruebas de Stellar (testnet), con cuentas desechables y sin dinero real. Las pruebas las hicimos nosotros; todavía no
hay usuarios.

## Estado actual

- **Contrato:** Árbitro v0.6, sin cambios desde el 17-12-2026. Hash del wasm en testnet (compilado con `demo`):
  `1c2d31d90d467d92b6df5b1ce59121e0929d5fd707478b1089b15f3ebda9553d`.
- **Pruebas automáticas:** 68, todas pasan, con y sin la opción `demo`.
- **Página:** muestra los casos sin disputa de una venta entre desconocidos. El caso con árbitro existe en el contrato
  y está probado, pero la página lo deja para la próxima etapa.

## Pruebas automáticas del contrato

| Fecha | Qué se corrió | Resultado |
|---|---|---|
| 17-12-2026 | `cargo test` tras eliminar el acuse de recibo (v0.6) | 68 pasan |
| 19-12-2026 | `cargo test` y `cargo test --features demo` en este repositorio, con la estructura nueva de carpetas | 68 pasan en ambos |

Las pruebas corren contra el contrato compilado de Trustless Work, que no se incluye aquí porque su repositorio no
tiene licencia. Por la misma razón no se versionan las instantáneas que generan las pruebas (`test_snapshots/`), que
contienen ese contrato compilado. Cómo prepararlas: [`contract/README.md`](../contract/README.md).

Casos que cubren, entre otros: cuenta congelada que no bloquea a la otra parte, depósito en exceso que vuelve al
comprador, acciones justo en el segundo del plazo, árbitro sustituto, entrega falsa a última hora y roles repetidos
rechazados al crear.

## Casos completos en testnet, por script (17-12-2026)

Con 100 XLM, sin Reflector ni cifrado. Detalle paso a paso en [`evidencia-testnet.json`](../evidencia-testnet.json).

| Caso | Resultado | Transacciones |
|---|---|---|
| El comprador calla | 99,7 XLM al vendedor | [entrega](https://stellar.expert/explorer/testnet/tx/d7d77523308b0c632133831c8520917ee7bd350d8c4bf136c014d2c52d71fbed), [pago](https://stellar.expert/explorer/testnet/tx/9ab33b228f5dfebae21c33b381860fc074e4875fc02b55d883cb413ea577e506), [retiro](https://stellar.expert/explorer/testnet/tx/47fbc182b609a5d24d417766727d9dc10bd51d1378ddddf077d8048ff3cd4210) |
| El comprador reclama, fallo 30/70 | 29,91 al comprador, 69,79 al vendedor, 10 al árbitro | [fallo](https://stellar.expert/explorer/testnet/tx/6b66e5594c05b973fb6c67058f7701932f71173e6beacac55c3327b38fbc7a7f), [reparto](https://stellar.expert/explorer/testnet/tx/0bd73942fed58da02196813df1d7587d3a1bbe34a73442fdbedda12e02831644) |
| El vendedor no entrega | 99,7 XLM de vuelta al comprador | [devolución](https://stellar.expert/explorer/testnet/tx/c0d6efb315ab483fe46df942b306458797594942a4a29f3a88599cda1b291e62), [retiro](https://stellar.expert/explorer/testnet/tx/58be9f3a5b32aac111d054b6b2651b178ff16b267a0ca03c4bb90c4f47421750) |

El script nombra los roles como cliente y proveedor; en una venta son comprador y vendedor.

## Casos completos en testnet, desde la página

Precio de $50.000 CLP convertido a XLM con Reflector al momento de crear cada venta. De estas corridas no guardamos
los identificadores de las transacciones; cada una se puede repetir desde la página, que enlaza cada paso al
explorador.

| Fecha | Dónde | Caso | Resultado |
|---|---|---|---|
| 17-12-2026 | local | El vendedor no entrega, en español y en inglés | El contrato rechaza la devolución anticipada (error 3); vencido el plazo vuelven 412,98 y 413,25 XLM |
| 17-12-2026 | local | El comprador calla, recargando la página a mitad del plazo | 412,98 XLM al vendedor; el avance sobrevive a la recarga |
| 17-12-2026 | local, 375 px, inglés | Reclamo y fallo 30/70 | 289,64 al vendedor, 124,13 al comprador, 10 al árbitro; sin desborde horizontal |
| 19-12-2026 | URL pública | El vendedor no entrega | Rechazo de la devolución anticipada (error 3); luego 411,55 XLM de vuelta |
| 19-12-2026 | local | El comprador confirma que recibió (botón nuevo) | 411,77 XLM al vendedor |
| 19-12-2026 | local, 375 px, inglés | Reclamo, intento de cobrar sin fallo, fallo 30/70 | El contrato rechaza el cobro; 288,24 al vendedor, 123,53 al comprador, 10 al árbitro |
| 19-12-2026 | URL pública | El comprador calla | 410,79 XLM al vendedor |
| 19-12-2026 | URL pública | El vendedor no entrega | Rechazo (error 3); luego 410,79 XLM de vuelta |
| 19-12-2026 | URL pública, diseño nuevo | El comprador confirma que recibió | 412,38 XLM al vendedor |
| 19-12-2026 | URL pública, diseño nuevo | El vendedor no entrega | Rechazo (error 3); luego 412,38 XLM de vuelta |
| 19-12-2026 | URL pública, lámina del puente | El comprador confirma que recibió | 414,69 XLM al vendedor; la moneda termina en la orilla del vendedor |
| 19-12-2026 | URL pública, lámina del puente | El vendedor no entrega | Rechazo (error 3); luego 414,69 XLM de vuelta; la moneda vuelve a la orilla del comprador |

Los montos varían porque el tipo de cambio se lee en cada venta. La diferencia con el depósito es el 0,3 % que
descuenta el contrato de Trustless Work.

## Decisiones

| Fecha | Decisión | Por qué |
|---|---|---|
| 17-12-2026 | La entrega abre el plazo para reclamar sin acuse de recibo (v0.6) | Exigir la confirmación del comprador dejaba el pago en manos de quien calla |
| 19-12-2026 | El proyecto se publica como Receptum, en repositorio propio, con licencia Apache 2.0 | La hackathon exige repositorio público; sin licencia nadie puede reutilizarlo |
| 19-12-2026 | El caso pasa de freelancers a ventas entre desconocidos, tipo Marketplace | Es un problema que cualquiera reconoce: pagar por algo que no llega |
| 19-12-2026 | Se agrega la confirmación del comprador en la página | En una venta en persona lo normal es confirmar en el momento; el contrato ya lo permitía (`approve_early`) |
| 19-12-2026 | La página muestra solo los casos sin disputa | Son los más comunes. El caso "el vendedor dice que entregó y el comprador dice que no recibió" requiere árbitro, fianza del vendedor y decidir quién paga; queda para la próxima etapa |
| 19-12-2026 | Receptum no cobra mientras nadie reclama | La idea es cobrar solo cuando interviene un árbitro. Hoy el contrato exige comisión de plataforma cero |
| 19-12-2026 | Rediseño visual encargado a dos agentes sin contexto previo: uno diseña, otro critica y mide | El primer diseño no convencía; el segundo agente midió contraste (mínimo 5,96:1 en claro y 7,74:1 en oscuro) y tiempo de dibujo (hasta 19 ms) |
| 19-12-2026 | Tercera estética, hecha siguiendo guías públicas de diseño: `frontend-design` (Anthropic), Web Interface Guidelines (Vercel) e Impeccable como lectura | La anterior usaba vicios que esas guías rechazan (rótulo sobre el titular, sombras duras, tarjetas iguales) y en celular el botón principal quedaba fuera del primer pantallazo. Ahora termina a 762 px de 812 |
| 19-12-2026 | Se retiraron del repositorio las instantáneas de prueba | Incluían el contrato compilado de Trustless Work, que no tiene licencia |

## Lo que la investigación dejó claro

- Los esquemas que funcionan a escala dependen de una ley que obliga a depositar, de una plataforma dueña del pago o
  de un tercero que certifica la entrega. Ninguno cobra honorario por cada disputa.
- En Chile falta una forma simple de entrar y salir en pesos hacia Stellar.
- Trustless Work no tiene plazos en cadena y un tercero los pidió en su repositorio
  ([issue 132](https://github.com/Trustless-Work/trustlesswork-smart-contract-stellar/issues/132)). Para dos partes y
  un plazo simple, Stellar ya ofrece saldos reclamables (claimable balances).

## Próxima etapa

- El caso en disputa en la página: reclamo del comprador, fianza del vendedor y un fallo que cargue el costo del
  árbitro al que pierde.
- Aviso real al comprador cuando el vendedor marca la entrega, con constancia.
- Billetera propia de cada persona en lugar de cuentas desechables en el navegador.
