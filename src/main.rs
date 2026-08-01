mod metrics;

use std::thread;
use std::time::Duration;

use cocoa::appkit::{
    NSApplication, NSApplicationActivationPolicyAccessory, NSMenu, NSMenuItem, NSStatusBar,
    NSVariableStatusItemLength,
};
use cocoa::base::{id, nil};
use cocoa::foundation::{NSAutoreleasePool, NSString};
use objc::{class, msg_send, sel, sel_impl};

use metrics::ThermalMetrics;

extern "C" {
    static _dispatch_main_q: std::ffi::c_void;
    fn dispatch_async_f(
        queue: *const std::ffi::c_void,
        context: *mut std::ffi::c_void,
        work: extern "C" fn(*mut std::ffi::c_void),
    );
}

struct UiUpdatePayload {
    status_item: id,
    metrics: ThermalMetrics,
}

extern "C" fn perform_ui_update_on_main_thread(context: *mut std::ffi::c_void) {
    let _ = std::panic::catch_unwind(|| unsafe {
        let payload = Box::from_raw(context as *mut UiUpdatePayload);
        set_status_item_dot(payload.status_item, payload.metrics.is_alert_condition());
        create_and_set_menu(payload.status_item, &payload.metrics);
    });
}

/// Format and print thermal metrics to terminal output
fn print_metrics_to_terminal(metrics: &ThermalMetrics) {
    println!("\n==================================================");
    println!("  Mac Thermal Monitor Status Report");
    println!("==================================================");

    if metrics.has_error {
        if let Some(ref err) = metrics.error_message {
            println!("  ⚠️ Warning / Error: {}", err);
        }
    }

    let alert_str = if metrics.is_alert_condition() {
        "🔴 ALERT (Threshold Exceeded / Throttled)"
    } else {
        "⚪ Normal"
    };

    println!("  Status Indicator      : {}", alert_str);
    println!("  CPU Thermal level     : {:.2}", metrics.cpu_thermal_level);
    println!("  GPU Thermal level     : {:.2}", metrics.gpu_thermal_level);
    println!("  Fan speed             : {:.2} rpm", metrics.fan_speed);
    println!("  CPU die temperature   : {:.2} °C", metrics.cpu_die_temp);
    println!("  GPU die temperature   : {:.2} °C", metrics.gpu_die_temp);

    if metrics.cpu_speed_limit < 100 {
        println!("  CPU Speed Limit       : {}% *** (Throttled)", metrics.cpu_speed_limit);
    } else {
        println!("  CPU Speed Limit       : 100% (Full Speed)");
    }
    println!("==================================================");
}

unsafe fn create_menu_item(title: &str) -> id {
    let title_nsstring = NSString::alloc(nil).init_str(title);
    let empty_key = NSString::alloc(nil).init_str("");
    NSMenuItem::alloc(nil).initWithTitle_action_keyEquivalent_(
        title_nsstring,
        sel!(nop:),
        empty_key,
    )
}

unsafe fn set_status_item_dot(status_item: id, is_alert: bool) {
    let dot_str = if is_alert { " 🔴 " } else { " ⚪ " };
    let title_nsstring = NSString::alloc(nil).init_str(dot_str);
    let button: id = msg_send![status_item, button];

    if button != nil {
        let font: id = msg_send![class!(NSFont), systemFontOfSize: 14.0f64];
        let _: () = msg_send![button, setFont: font];
        let _: () = msg_send![button, setTitle: title_nsstring];
    }
    let _: () = msg_send![status_item, setVisible: cocoa::base::YES];
}

unsafe fn create_and_set_menu(status_item: id, metrics: &ThermalMetrics) {
    let menu = NSMenu::new(nil);

    if metrics.has_error {
        if let Some(ref err) = metrics.error_message {
            let err_item = create_menu_item(&format!("⚠️ {}", err));
            menu.addItem_(err_item);
            let sep = NSMenuItem::separatorItem(nil);
            menu.addItem_(sep);
        }
    }

    // 1. CPU Thermal level (> 110 triggers alert / ***)
    let cpu_thermal_str = if metrics.cpu_thermal_level > 110.0 {
        format!("CPU Thermal level: {:.0} ***", metrics.cpu_thermal_level)
    } else {
        format!("CPU Thermal level: {:.0}", metrics.cpu_thermal_level)
    };
    menu.addItem_(create_menu_item(&cpu_thermal_str));

    // 2. GPU Thermal level (> 100 triggers alert / ***)
    let gpu_thermal_str = if metrics.gpu_thermal_level > 100.0 {
        format!("GPU Thermal level: {:.0} ***", metrics.gpu_thermal_level)
    } else {
        format!("GPU Thermal level: {:.0}", metrics.gpu_thermal_level)
    };
    menu.addItem_(create_menu_item(&gpu_thermal_str));

    // 3. Fan speed (displayed, does not trigger alert)
    let fan_str = format!("Fan: {:.2} rpm", metrics.fan_speed);
    menu.addItem_(create_menu_item(&fan_str));

    // 4. CPU die temperature
    let cpu_temp_str = format!("CPU die temperature: {:.2} C", metrics.cpu_die_temp);
    menu.addItem_(create_menu_item(&cpu_temp_str));

    // 5. GPU die temperature
    let gpu_temp_str = format!("GPU die temperature: {:.2} C", metrics.gpu_die_temp);
    menu.addItem_(create_menu_item(&gpu_temp_str));

    // 6. CPU Speed Limit (only if throttled / < 100)
    if metrics.cpu_speed_limit < 100 {
        let speed_str = format!("CPU_Speed_Limit = {} ***", metrics.cpu_speed_limit);
        menu.addItem_(create_menu_item(&speed_str));
    }

    let sep = NSMenuItem::separatorItem(nil);
    menu.addItem_(sep);

    // Quit item
    let quit_title = NSString::alloc(nil).init_str("Quit");
    let empty_key = NSString::alloc(nil).init_str("");
    let quit_item = NSMenuItem::alloc(nil).initWithTitle_action_keyEquivalent_(
        quit_title,
        sel!(terminate:),
        empty_key,
    );
    menu.addItem_(quit_item);

    let _: () = msg_send![status_item, setMenu: menu];
}

fn main() {
    println!("==================================================");
    println!("  Mac Thermal Monitor Initializing...");
    println!("  Starting menubar icon & background thread...");
    println!("==================================================");

    unsafe {
        let _pool = NSAutoreleasePool::new(nil);

        let app_instance = NSApplication::sharedApplication(nil);
        app_instance.setActivationPolicy_(NSApplicationActivationPolicyAccessory);

        let status_bar = NSStatusBar::systemStatusBar(nil);
        let status_item = status_bar.statusItemWithLength_(NSVariableStatusItemLength);
        let _: () = msg_send![status_item, retain];

        // 1. Immediately display initial status dot (⚪) on menubar
        set_status_item_dot(status_item, false);

        let status_item_ptr = status_item as usize;

        // 2. Background thread: non-blocking sampling, then dispatch UI update to main thread
        thread::spawn(move || loop {
            let metrics = ThermalMetrics::collect();
            print_metrics_to_terminal(&metrics);

            let payload = Box::new(UiUpdatePayload {
                status_item: status_item_ptr as id,
                metrics,
            });
            let raw_ctx = Box::into_raw(payload) as *mut std::ffi::c_void;

            dispatch_async_f(
                &_dispatch_main_q as *const _ as *mut std::ffi::c_void,
                raw_ctx,
                perform_ui_update_on_main_thread,
            );

            thread::sleep(Duration::from_secs(15));
        });

        app_instance.run();
    }
}
