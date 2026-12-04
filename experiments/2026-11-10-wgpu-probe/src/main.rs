//! Windows DX12 bootstrap probe, separate from the Python-independent model.
//!
//! This submits a buffer clear and waits for completion. It neither renders a
//! line nor measures performance; CPU/software adapters are explicitly rejected.

use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    pollster::block_on(probe())
}

async fn probe() -> Result<(), Box<dyn std::error::Error>> {
    if !wgpu::Instance::enabled_backend_features().contains(wgpu::Backends::DX12) {
        return Err("this initial probe requires a Windows DX12 build".into());
    }
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(descriptor);
    let adapters = instance.enumerate_adapters(wgpu::Backends::DX12).await;
    for adapter in &adapters {
        println!("adapter={:?}", adapter.get_info());
    }
    let adapter = adapters
        .into_iter()
        .find(|adapter| {
            matches!(
                adapter.get_info().device_type,
                wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
            )
        })
        .ok_or("no hardware integrated/discrete DX12 adapter found; no software fallback")?;
    println!("selected={:?}", adapter.get_info());
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("PlotQ bootstrap probe"),
            ..Default::default()
        })
        .await?;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("PlotQ clear destination"),
        size: 4,
        usage: wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("PlotQ bootstrap clear"),
    });
    encoder.clear_buffer(&buffer, 0, None);
    let submission = queue.submit([encoder.finish()]);
    device.poll(wgpu::PollType::Wait {
        submission_index: Some(submission),
        timeout: Some(Duration::from_secs(10)),
    })?;
    println!(
        "GPU_QUEUE_COMPLETED operation=clear-buffer bytes=4 rendering=NOT_IMPLEMENTED performance=NOT_MEASURED"
    );
    Ok(())
}
