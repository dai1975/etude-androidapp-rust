#!/bin/bash
RUST_LOG=info cargo run --bin method3-client &
CLIENT_PID=$!
sleep 5

RUST_LOG=info cargo run --bin method3-host &
HOST_PID=$!
sleep 15

kill -s INT $CLIENT_PID
kill -s INT $HOST_PID
