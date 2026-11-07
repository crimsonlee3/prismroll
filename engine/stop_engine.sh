#!/bin/bash
# Stops the background TrueMIDI engine (frees memory when you're done).
pkill -f "truemidi_engine.server" && echo "TrueMIDI engine stopped" || echo "Engine was not running"
