# ARA 418 — Sino

.PHONY: build test demo serve grafico check clean

build:
	cargo build --release

test:
	cargo test

demo: build
	./bin/ara418 demo

serve: build
	./bin/ara418 serve

grafico: build
	./bin/ara418 grafico assets/grafico.svg

check: test grafico
	./bin/ara418 grafico /tmp/grafico-418.svg
	diff assets/grafico.svg /tmp/grafico-418.svg

clean:
	cargo clean
