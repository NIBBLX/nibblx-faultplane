CXX ?= g++
CXXFLAGS := -std=c++20 -O3 -Wall -Wextra -Werror -pthread -I../engine-io/include

.PHONY: all run clean

all: build/fault_bench

build:
	mkdir -p build

build/fault_bench: src/fault_bench.cpp ../engine-io/build/libfaultplane_io.a | build
	$(CXX) $(CXXFLAGS) src/fault_bench.cpp ../engine-io/build/libfaultplane_io.a -o $@

run: build/fault_bench
	./build/fault_bench

clean:
	rm -rf build
