#!/bin/bash
# Mac Thermal Monitor - Service Management Script

PLIST=~/Library/LaunchAgents/com.macthermal.monitor.plist
BINARY=/Users/fil/Code/mac_thermal_monitor/target/release/mac_thermal_monitor

case "$1" in
    start)
        echo "Starting Mac Thermal Monitor..."
        launchctl load "$PLIST"
        echo "Started. Check your menubar for ⚪ icon."
        ;;
    stop)
        echo "Stopping Mac Thermal Monitor..."
        launchctl unload "$PLIST"
        echo "Stopped."
        ;;
    restart)
        echo "Restarting Mac Thermal Monitor..."
        launchctl unload "$PLIST" 2>/dev/null
        sleep 1
        launchctl load "$PLIST"
        echo "Restarted."
        ;;
    status)
        if launchctl list | grep -q com.macthermal.monitor; then
            echo "✅ Mac Thermal Monitor is running"
            echo ""
            echo "Process info:"
            ps aux | grep mac_thermal_monitor | grep -v grep
        else
            echo "❌ Mac Thermal Monitor is not running"
        fi
        ;;
    logs)
        echo "=== Stdout Log ==="
        tail -20 /tmp/mac_thermal_monitor.log 2>/dev/null || echo "No log file"
        echo ""
        echo "=== Stderr Log ==="
        tail -20 /tmp/mac_thermal_monitor.err 2>/dev/null || echo "No error log"
        ;;
    uninstall)
        echo "Uninstalling Mac Thermal Monitor autostart..."
        launchctl unload "$PLIST" 2>/dev/null
        rm -f "$PLIST"
        echo "Uninstalled. You can still run manually: $BINARY"
        ;;
    *)
        echo "Mac Thermal Monitor - Service Management"
        echo ""
        echo "Usage: $0 {start|stop|restart|status|logs|uninstall}"
        echo ""
        echo "Commands:"
        echo "  start     - Start the service (will autostart on login)"
        echo "  stop      - Stop the service"
        echo "  restart   - Restart the service"
        echo "  status    - Check if service is running"
        echo "  logs      - View recent logs"
        echo "  uninstall - Remove autostart (keeps the binary)"
        ;;
esac
