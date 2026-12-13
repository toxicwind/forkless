#!/bin/bash
# Probe every FaceSpec claim live. Exits 1 naming any broken cell.
exec forkless -c doctor
