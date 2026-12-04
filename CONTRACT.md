# CONTRATO — cortex9-flaky-bisect (`fbisect`)

## Dolor
`git bisect` supone que el test es determinista. Si el bug aparece en el 30 % de las corridas, una sola pasada verde marca
como "good" un commit malo y la bisección termina, con total seguridad, en el commit equivocado. Reintentar N veces en cada
paso es caro y aun así falla.

## Modelo (dominio puro)
- Commits `c0..c(m-1)` en orden de ancestría: `c0` es el bueno conocido, `c(m-1)` el malo conocido.
- Hipótesis `k ∈ 1..m-1`: el culpable es `ck`, así que los commits `≥ k` son malos.
- Una corrida en un commit malo falla con probabilidad `p` (desconocida); en uno bueno, con `q` (falsos rojos, por defecto 0,001).
- Si `p` se conoce (por ejemplo, del historial de CI) se usa fija. Si no, la posterior es **conjunta** sobre `(k, p)`
  con `p` en una grilla de 20 valores (0,05 … 1,00) y prior uniforme.
- Cada resultado multiplica la posterior por su verosimilitud y se renormaliza.
- **Próxima prueba**: el commit que maximiza la ganancia de información esperada sobre `k`
  (entropía actual − entropía esperada tras fallar o pasar), calculada en O(m) por paso con sumas prefijas.
- **Corte**: cuando `P(k) ≥ confianza` (0,95 por defecto) o se agota el presupuesto de corridas.
- Los commits que no se pueden probar (código 125, como en `git bisect run`) quedan excluidos de la elección.
- Simulador determinista (generador propio con semilla) y la estrategia de comparación: bisect con R reintentos por paso.

## Puertos
- `Repo`: lista de commits `good..bad` (ancestry path) y preparación de un commit para probarlo.
- `Runner`: ejecuta la prueba y devuelve Falla, Pasa u Omitido.
- `Journal`: guarda y recupera las observaciones para poder retomar.

## Adaptadores
- `git`: `git rev-list --ancestry-path --first-parent`, y un **worktree propio** separado (no toca el árbol del usuario).
- `shell`: `sh -c CMD` en el worktree; 0 pasa, 125 omite, otro código falla.
- `journal`: JSON en `.git/fbisect.json`.

## CLI
```
fbisect run --good REV --bad REV [--fail-rate P] [--confidence 0.95] [--max-runs 300] [--good-fail-rate 0.001]
            [--timeout SEG] [--fresh] [--keep-worktree] [--json] -- CMD...
fbisect simulate [--commits 500] [--fail-rate 0.3] [--good-fail-rate 0] [--known-rate] [--trials 400]
                 [--retries 10,13,15] [--confidence 0.95] [--seed 1] [--json]
```
Códigos: 0 culpable encontrado con la confianza pedida; 3 presupuesto agotado (se informa el mejor candidato); 1 error.

## Aceptación
Repo simulado de 500 commits; en los commits malos el test falla el 30 % de las veces; 400 ensayos con los mismos
culpables y semillas para cada estrategia; bisect con R = 5 … 20 reintentos como referencia.
- Tasa conocida (0,3): acierto ≥ 95 % con al menos 15 % menos corridas promedio que el R más barato que llega a 95 %.
- Tasa estimada: acierto ≥ 95 % con `--confidence 0.98`.
- Con 2 % de falsos rojos en commits buenos: fbisect ≥ 95 %; bisect queda por debajo de 60 % con cualquier R.
- Tests de dominio: conservación de la masa de probabilidad, efecto de una falla conclusiva, ganancia de información
  igual a la calculada por fuerza bruta y nunca negativa, determinismo de la simulación, reanudación idéntica.
- Prueba de punta a punta con un repo git real y un test intermitente.
