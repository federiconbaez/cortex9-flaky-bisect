# cortex9-flaky-bisect (`fbisect`)

`git bisect` para **tests intermitentes**. En lugar de marcar cada commit como bueno o malo, mantiene una **probabilidad sobre cuál es el culpable**, elige el próximo commit que más información aporta y repite solo donde hace falta.

```bash
cargo install --git https://github.com/federiconbaez/cortex9-flaky-bisect
fbisect run --good v1.4.0 --bad main --fail-rate 0.3 -- cargo test -q pago::reintentos
```

## El problema

Un commit hizo que un test falle 3 de cada 10 veces. Con `git bisect`, una pasada verde en un commit malo lo marca como "good" y la bisección termina en el commit equivocado sin avisar. Repetir cada paso N veces lo arregla a medias. Además, cuesta caro, y si el test ya tenía algún falso rojo antes del bug, un solo rojo en un commit bueno lo arruina igual.

## Resultados (`make demo`: 500 commits, 400 ensayos con los mismos culpables y semillas)

**Tasa de falla conocida** (por ejemplo, del historial de CI: "falla 3 de cada 10"):

| estrategia | acierto | corridas promedio |
|---|---|---|
| **fbisect** | **96,8 %** | **53,5** |
| bisect ×12 reintentos (el más barato que llega a 95 %) | 95,0 % | 66,8 |
| bisect ×15 reintentos | 99,0 % | 80,2 |

**Con 2 % de falsos rojos en commits buenos**, bisect con reintentos se rompe y fbisect no:

| estrategia | acierto | corridas promedio |
|---|---|---|
| **fbisect** | **96,2 %** | 77,8 |
| bisect ×10 / ×15 / ×20 | 43 % / 29 % / 18 % | 60 / 88 / 115 |

**Sin decirle la tasa**, fbisect la estima mientras biseca. Con `--confidence 0.98` acierta el 97,2 % con 80,5 corridas, unas 10 más que bisect ×13 (95,8 %). Lo que se gana en ese caso es que no hay que elegir un número de reintentos a ciegas y que los falsos rojos no lo rompen.

La demo también arma un repo git real de 60 commits con un test que falla ~30 % desde `c41` y lo encuentra (con `--fail-rate 0.25`, por debajo de la real):

```
culpable: 411813ff3284 c41
P = 97.9 % tras 41 corridas (0 retomadas) sobre 60 commits; tasa de falla dada 0.25
  también: ab9af6b00fdc   1.3 %  c40
  también: 9f76ff049999   0.3 %  c39
```

## Cómo funciona

- Hipótesis `k`: el culpable es el commit `k`, así que todos los commits desde `k` son malos.
- En un commit malo la prueba falla con probabilidad `p`; en uno bueno, con `q` (`--good-fail-rate`, por defecto 0,001).
- Con `--fail-rate`, `p` queda fija. Sin esa opción, la posterior es conjunta sobre `(k, p)`, con `p` en una grilla de 0,05 a 1,00.
- Cada resultado multiplica la posterior por su verosimilitud.
- El próximo commit es el que **maximiza la ganancia de información esperada** sobre `k`. Se calcula para todos los commits en O(commits) con sumas prefijas, y un test la compara con la fuerza bruta.
- Termina cuando un commit llega a la confianza pedida o se agota `--max-runs`.

## Uso

```bash
fbisect run --good REV [--bad HEAD] [--fail-rate P] [--confidence 0.95] [--max-runs 300]
            [--good-fail-rate 0.001] [--timeout SEG] [--fresh] [--keep-worktree] [--verbose] [--json] -- CMD...
fbisect simulate [--commits 500] [--fail-rate 0.3] [--known-rate] [--good-fail-rate 0]
                 [--trials 400] [--retries 10,13,15] [--confidence 0.95] [--seed 1] [--json]
```

- La prueba corre con `sh -c` en un **worktree propio** (`.git/fbisect-worktree`): tu árbol de trabajo y tu `HEAD` no cambian. Recibe el commit en `FBISECT_COMMIT`.
- Código de la prueba: `0` pasa, `125` no se puede probar (igual que en `git bisect run`) y cualquier otro falla. Si se excede `--timeout`, cuenta como falla.
- Cada resultado se guarda en `.git/fbisect.json`. Si cortás la ejecución, el próximo `fbisect run` con los mismos extremos **retoma** donde quedó; `--fresh` empieza de cero.
- Códigos de salida: `0` culpable encontrado con la confianza pedida, `3` presupuesto agotado (se informa el mejor candidato), `1` error.

**Si no sabés la tasa exacta, pasá un valor menor.** Subestimarla cuesta más corridas, pero sobrestimarla da confianza de más: en la simulación, decir 0,4 cuando es 0,3 baja el acierto al 81 %.

## Arquitectura (hexagonal)

```
 main.rs ──► app::bisect ──► domain (puro): posterior · session · sim
                │
   puertos: Repo            Runner           Journal
                │              │                │
 adaptadores: git (rev-list,   sh -c con        JSON en .git/
              worktree propio) timeout
```

`scripts/check-hexagonal.sh` falla si `src/domain` hace E/S.

## Desarrollo

```bash
make lint   # fmt + clippy -D warnings + chequeo hexagonal
make test   # dominio, aceptación (3 escenarios × 400 ensayos) y punta a punta con git real
make demo
```

## Límites

- Sigue la línea principal (`--first-parent`). Un culpable dentro de una rama mergeada aparece como su commit de merge.
- Supone que las corridas son independientes. Si el test depende de un estado que queda entre corridas, conviene limpiarlo en el comando.
- La ganancia de información mira un paso adelante: no es la política óptima, pero en la simulación ya supera a los reintentos fijos.
