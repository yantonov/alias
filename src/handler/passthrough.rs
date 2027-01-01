use crate::config::Configuration;
use crate::environment::Environment;
use crate::handler::default::call_the_target;
use crate::handler::get_executable;
use crate::process;

pub fn try_passthrough(environment: &Environment, configuration: &Configuration, args: &[&str]) {
    let executable = match get_executable(environment, configuration) {
        Ok(Some(exe)) => exe,
        _ => return,
    };

    let arguments = args.iter().map(|s| (*s).into()).collect();
    if let Ok(context) = call_the_target(configuration, environment, &executable, arguments) {
        let _ = process::try_execute_forwarded(&context);
    }
}
