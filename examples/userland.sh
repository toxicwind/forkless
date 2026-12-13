#!/bin/bash
# Provision the owned GNU userland (idempotent) and smoke-verify every bin.
exec forkless -c 'userland install'
