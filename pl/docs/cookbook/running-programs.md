---
category: running-programs
title: Uruchamianie programów i zadania w tle
---
<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- https://github.com/DanacoOfficial | support@danaco-group.pl -->
<!-- -->
<!-- Module:           docs/cookbook/running-programs.md -->
<!-- Responsibility:   Documents Running programs and background jobs. -->
<!-- Dependencies:     none -->
<!-- Author:           Danaco Official -->
<!-- Version:          0.1.14, 2026-11-30 -->
<!-- License:          see the LICENSE file or https://www.danaco-group.pl -->
<a id="running-programs-and-background-jobs"></a>

# Uruchamianie programów i zadania w tle

<a id="run-a-program-in-a-directory"></a>

## Uruchomienie programu w katalogu

Uruchom budowanie w katalogu projektu.

```nurt example
run ["make", "build"] cwd: "/home/user/app"
```

```text expected
exit_code
```

```bash
cd /home/user/app && make build
```

<a id="fail-when-the-exit-code-is-not-zero"></a>

## Błąd, gdy kod zakończenia jest różny od zera

Uruchom program i spraw, aby zakończył się błędem, o ile nie zakończy się kodem 0.

```nurt example
run ["go", "test", "./..."] cwd: "/home/user/app" |> assert exit_code: 0
```

```text expected
exit_code
```

<a id="pass-environment-variables"></a>

## Przekazanie zmiennych środowiskowych

Uruchom program z dodatkową zmienną środowiskową.

```nurt example
run ["npm", "test"] cwd: "/home/user/app" env: {"CI": "1"}
```

```text expected
exit_code
```

```bash
CI=1 npm test
```

<a id="limit-the-run-time"></a>

## Ograniczenie czasu działania

Zatrzymaj program, który działa dłużej niż minutę.

```nurt example
run ["make", "test"] cwd: "/home/user/app" timeout: 60s
```

```text expected
timed_out
```

<a id="show-only-the-errors-of-a-long-output"></a>

## Wyświetlanie samych błędów z długiego wyjścia

Pokaż wiersze wyglądające na błędy, pierwsze 5 wierszy i ostatnie 10 wierszy.

```nurt example
run ["npm", "test"] cwd: "/home/user/app" show: errors head: 5 tail: 10
```

```text expected
exit_code
```

```bash
npm test 2>&1 | tail -n 50
```

<a id="start-a-program-in-the-background"></a>

## Uruchomienie programu w tle

Uruchom długie budowanie i natychmiast wróć.

```nurt example
run ["npm", "run", "build"] cwd: "/home/user/app" background: true
```

```text expected
job
```

```bash
npm run build > out.log 2>&1 &
```

<a id="read-the-output-of-a-background-job"></a>

## Odczyt wyjścia zadania w tle

Odczytaj ostatnie 20 wierszy wyjścia zadania.

```nurt example
jobs "j1" tail: 20
```

```text expected
j1
```

<a id="wait-for-a-job"></a>

## Oczekiwanie na zadanie

Poczekaj do 30 sekund na zakończenie zadania.

```nurt example
jobs "j1" wait: 30s
```

```text expected
j1
```

<a id="list-the-running-jobs"></a>

## Wyświetlanie działających zadań

Wyświetl zadania, które nadal działają.

```nurt example
jobs state: running
```

```text expected
running
```

<a id="stop-a-job"></a>

## Zatrzymanie zadania

Zatrzymaj działające zadanie.

```nurt example
jobs "j1" |> stop
```

```text expected
j1
```

<a id="retry-a-failed-job"></a>

## Ponowienie nieudanego zadania

Uruchom nieudane zadanie ponownie z tymi samymi argumentami.

```nurt example
jobs "j1" |> retry
```

```text expected
j1
```

<a id="list-the-files-a-program-changed"></a>

## Wyświetlanie plików zmienionych przez program

Uruchom program formatujący i wyświetl pliki, które zmienił.

```nurt example
run ["gofmt", "-w", "."] cwd: "/home/user/app" watch: ["/home/user/app"]
```

```text expected
exit_code
```

<a id="pause-for-a-number-of-seconds"></a>

## Pauza przez podaną liczbę sekund

Poczekaj pięć sekund przed następnym wywołaniem.

```nurt example
sleep 5s
```

```text expected
5s
```

<a id="run-the-tests-and-read-the-failures"></a>

## Uruchomienie testów i odczyt niepowodzeń

Uruchom testy projektu i pokaż co najwyżej 10 niepowodzeń, każde z 5 wierszami komunikatu.

```nurt example
test.run "/home/user/app" failures: 10 message_lines: 5
```

```text expected
test_run
```

<a id="feed-a-file-to-a-program"></a>

## Przekazanie pliku programowi

Uruchom program z zawartością pliku jako jego standardowym wejściem.

```nurt example
run ["sort", "-u"] stdin: "/home/user/app/names.txt" cwd: "/home/user/app"
```

```text expected
exit_code
```

```bash
sort -u < /home/user/app/names.txt
```

<a id="stop-a-program-that-produces-no-output"></a>

## Zatrzymanie programu, który nie generuje wyjścia

Zatrzymaj instalację, która przez dwie minuty nic nie wypisuje.

```nurt example
run ["npm", "install"] cwd: "/home/user/app" idle_timeout: 2m
```

```text expected
exit_code
```

<a id="show-only-warnings-and-errors-with-context"></a>

## Wyświetlanie samych ostrzeżeń i błędów z kontekstem

Połącz strumień błędów z wyjściem i zachowaj wiersze pasujące do wzorca wraz z dwoma wierszami kontekstu.

```nurt example
run ["make"] cwd: "/home/user/app" merge_stderr: true filter: /warning|error/ context: 2
```

```text expected
exit_code
```

```bash
make 2>&1 | grep -E -C 2 'warning|error'
```

<a id="run-with-a-clean-environment"></a>

## Uruchomienie z czystym środowiskiem

Uruchom program bez środowiska sesji i z jedną zmienną.

```nurt example
run ["env"] inherit_env: none env: {"LANG": "C"} cwd: "/home/user/app"
```

```text expected
LANG
```

```bash
env -i LANG=C env
```

<a id="limit-the-resources-of-a-program"></a>

## Ograniczenie zasobów programu

Uruchom budowanie z niskim priorytetem i limitem pamięci.

```nurt example
run ["make", "-j4"] cwd: "/home/user/app" max_memory: 2gb priority: low
```

```text expected
exit_code
```

```bash
nice -n 19 make -j4
```

<a id="run-a-program-for-each-file"></a>

## Uruchomienie programu dla każdego pliku

Uruchom optymalizator obrazów dla każdego pliku PNG, po cztery naraz, po 8 plików na wywołanie.

```nurt example
find "/home/user/app/img" glob: "**/*.png" |> run ["optipng", "-o2"] parallel: 4 batch: 8 cwd: "/home/user/app/img"
```

```text expected
exit_code
```

```bash
find /home/user/app/img -name '*.png' -print0 | xargs -0 -n 8 -P 4 optipng -o2
```

<a id="name-a-background-job"></a>

## Nazwanie zadania w tle

Uruchom budowanie wydania jako zadanie z etykietą.

```nurt example
run ["make", "release"] cwd: "/home/user/app" background: true label: "release-build" description: "Release build of the application"
```

```text expected
release-build
```

<a id="report-progress-and-a-summary-of-a-run"></a>

## Raportowanie postępu i podsumowania uruchomienia

Raportuj wiersze z wartościami procentowymi uruchomienia i zachowaj wiersz podsumowujący wynik.

```nurt example
run ["cargo", "test"] cwd: "/home/user/app" progress: /\d+%/ summary: [/test result/]
```

```text expected
summary_lines
```

<a id="read-the-errors-of-a-job"></a>

## Odczyt błędów zadania

Odczytaj wiersze wyjścia zadania pasujące do wzorca, z dwoma wierszami kontekstu.

```nurt example
jobs "j1" view: output filter: /error/ context: 2
```

```text expected
j1
```

<a id="read-the-result-of-a-finished-job"></a>

## Odczyt wyniku zakończonego zadania

Odczytaj kod zakończenia i czas trwania zakończonego zadania.

```nurt example
jobs "j1" view: result
```

```text expected
exit_code
```

<a id="stop-a-job-gently"></a>

## Łagodne zatrzymanie zadania

Przerwij zadanie i daj mu dziesięć sekund na zakończenie, zanim zostanie zabite.

```nurt example
jobs "j1" |> stop signal: interrupt grace: 10s
```

```text expected
j1
```

<!-- Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved. -->
<!-- Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl -->
<!-- Support: support@danaco-group.pl -->
