---
command: db.restore
group: documents
summary: Wstawia z powrotem do tabel wiersze kopii, którą zachował db.sql lub db.restore, tylko dopóki tabele mają wiersze pozostawione przez zmianę.
since: 0.1.16
---
<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           website/translations/pl/docs/commands/db.restore.md -->
<!-- Responsibility:   Documents db.restore. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.18, 2026-12-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->

# db.restore

<a id="synopsis"></a>

## Składnia

```text
db.restore <id>
```

<a id="description"></a>

## Opis

`db.restore` jest operacją odwrotną, którą `undo` uruchamia dla `db.sql`. Czyta kopię `id` z katalogu stanu (jej manifest wskazuje silnik i zmienną środowiskową z połączeniem), blokuje tabele, odczytuje ich wiersze i porównuje SHA-256 wierszy z sumą, którą pozostawiła zmiana. Dopiero gdy każda tabela ma dokładnie te wiersze, opróżnia tabele i napełnia je wierszami kopii, w jednej transakcji. Gdy tabela zmieniła się od tamtej pory, polecenie kończy się błędem `E_LOG_CONFLICT`, wskazuje tabelę i liczby wierszy i niczego nie nadpisuje.

Przywrócenie zachowuje kopię wierszy, które zastępuje, więc `undo` tego przywrócenia albo `redo` wstawia późniejsze wiersze z powrotem. Z `preview` transakcja jest wycofywana, a wynik podaje liczbę wierszy i próbkę.

<a id="parameters"></a>

## Parametry

| Parametr | Typ | Wartość domyślna | Opis |
|---|---|---|---|
| `id` | `text` | wymagany | Identyfikator kopii, jak w zmianach wpisu (db:<id>:<table>). |

<a id="input-and-output"></a>

## Wejście i wyjście

| Forma | Wejście | Wyjście |
|---|---|---|
| default | `none` | `effect`, `row` |

<a id="effect"></a>

## Skutek

| Właściwość | Wartość |
|---|---|
| Kategoria | `change` |
| Skutek | `external` |
| Odwracalność | `reversible_if_preserved` |
| Implementacja | `system_program` |
| Warunki odwracalności | Przywrócenie jest zmianą z własną kopią, więc `undo` tego przywrócenia (albo `redo`) wstawia późniejsze wiersze z powrotem. Gdy tabela zmieniła się od czasu operacji, polecenie kończy się błędem E_LOG_CONFLICT, wskazuje tabelę i liczby wierszy i niczego nie nadpisuje. |
| External use | `system_program`: `psql`, `mysql`, `mariadb`; Program kliencki serwera wstawia wiersze z powrotem; sekret połączenia trafia do niego w środowisku, nigdy w argumentach. |

<a id="examples"></a>

## Przykłady

Przywróć tabele kopii.

```nurt example
db.restore "17f3a-9be2c41d7a0f3c55"
```

Pokaż wiersze, które zmieniłoby przywrócenie.

```nurt example
db.restore "17f3a-9be2c41d7a0f3c55" preview: true
```

Policz rekordy, które zwraca przywrócenie.

```nurt example
db.restore "17f3a-9be2c41d7a0f3c55" |> count
```

<a id="errors"></a>

## Błędy

| Kod | Znaczenie | Typowa poprawka |
|---|---|---|
| `E_LOG_CONFLICT` | Tabela zmieniła się po operacji albo ma już wiersze sprzed niej. | Odczytaj liczby wierszy z komunikatu; najpierw cofnij późniejsze zmiany. |
| `E_NOT_FOUND` | Kopii nie ma już w katalogu stanu albo zmienna środowiskowa z połączeniem nie jest ustawiona. | Ustaw zmienną, którą wskazuje manifest; usuniętej kopii nie da się przywrócić. |
| `E_SQL` | Serwer odrzucił przywrócenie. | Przeczytaj komunikat; nie zawiera żadnej części połączenia. |
| `E_IO` | Kopia jest uszkodzona. | Odtwórz bazę z kopii zapasowej. |

<a id="related"></a>

## Powiązane

`db.sql` robi kopię, `undo` i `redo` uruchamiają to polecenie.

<!-- Copyright (c) 2026 Dariusz Naharnowicz @Danaco Group. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
