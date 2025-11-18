let autoRefreshInterval = null;

// Initialize on page load
document.addEventListener('DOMContentLoaded', () => {
    loadServices();
    loadRegistry();
    toggleAutoRefresh();
});

// Tab switching
function showTab(tabName) {
    // Hide all tabs
    document.querySelectorAll('.tab-content').forEach(tab => {
        tab.classList.remove('active');
    });
    document.querySelectorAll('.tab-btn').forEach(btn => {
        btn.classList.remove('active');
    });

    // Show selected tab
    document.getElementById(`${tabName}-tab`).classList.add('active');
    event.target.classList.add('active');

    // Load content if needed
    if (tabName === 'registry') {
        loadRegistry();
    } else if (tabName === 'logs') {
        loadLogs();
    }
}

// Auto-refresh toggle
function toggleAutoRefresh() {
    const checkbox = document.getElementById('autoRefresh');

    if (autoRefreshInterval) {
        clearInterval(autoRefreshInterval);
        autoRefreshInterval = null;
    }

    if (checkbox.checked) {
        autoRefreshInterval = setInterval(() => {
            loadServices();
            loadRegistry();
        }, 5000);
    }
}

// Refresh all data
function refreshAll() {
    loadServices();
    loadRegistry();
    showToast('Refreshed successfully', 'success');
}

// Load services status
async function loadServices() {
    try {
        const response = await fetch('/api/status');
        const services = await response.json();

        const grid = document.getElementById('servicesGrid');
        grid.innerHTML = services.map(service => createServiceCard(service)).join('');
    } catch (error) {
        console.error('Failed to load services:', error);
        showToast('Failed to load services', 'error');
    }
}

// Create service card HTML
function createServiceCard(service) {
    const statusClass = service.running ? 'status-running' : 'status-stopped';
    const statusText = service.running ? 'Running' : 'Stopped';

    let healthClass = 'health-stopped';
    if (service.running) {
        if (service.health === 'Healthy' || service.health === 'Running') {
            healthClass = 'health-healthy';
        } else {
            healthClass = 'health-unhealthy';
        }
    }

    return `
        <div class="service-card">
            <div class="service-header">
                <div class="service-name">${service.name}</div>
                <div class="status-badge ${statusClass}">${statusText}</div>
            </div>

            <div class="service-details">
                <div class="service-detail">
                    <span class="detail-label">Port:</span>
                    <span>${service.port || 'N/A'}</span>
                </div>
                <div class="service-detail">
                    <span class="detail-label">PID:</span>
                    <span>${service.pid || 'N/A'}</span>
                </div>
                <div class="service-detail">
                    <span class="detail-label">Health:</span>
                    <span class="health-status ${healthClass}">${service.health}</span>
                </div>
            </div>

            <div class="service-actions">
                <button
                    class="btn btn-primary"
                    onclick="startService('${service.service_key}')"
                    ${service.running ? 'disabled' : ''}>
                    ▶ Start
                </button>
                <button
                    class="btn btn-warning"
                    onclick="restartService('${service.service_key}')"
                    ${!service.running ? 'disabled' : ''}>
                    🔄 Restart
                </button>
                <button
                    class="btn btn-danger"
                    onclick="stopService('${service.service_key}')"
                    ${!service.running ? 'disabled' : ''}>
                    ⏹ Stop
                </button>
            </div>
        </div>
    `;
}

// Service control functions
async function startService(service) {
    try {
        const response = await fetch('/api/start', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ service })
        });

        const result = await response.json();

        if (result.success) {
            showToast(result.message, 'success');
            setTimeout(loadServices, 2000);
        } else {
            showToast(result.error, 'error');
        }
    } catch (error) {
        showToast('Failed to start service', 'error');
    }
}

async function stopService(service) {
    try {
        const response = await fetch('/api/stop', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ service })
        });

        const result = await response.json();

        if (result.success) {
            showToast(result.message, 'success');
            setTimeout(loadServices, 1000);
        } else {
            showToast(result.error, 'error');
        }
    } catch (error) {
        showToast('Failed to stop service', 'error');
    }
}

async function restartService(service) {
    try {
        const response = await fetch('/api/restart', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ service })
        });

        const result = await response.json();

        if (result.success) {
            showToast(result.message, 'success');
            setTimeout(loadServices, 2000);
        } else {
            showToast(result.error, 'error');
        }
    } catch (error) {
        showToast('Failed to restart service', 'error');
    }
}

// Load service registry
async function loadRegistry() {
    try {
        const response = await fetch('/api/registry');
        const data = await response.json();

        const container = document.getElementById('registryContainer');

        if (data.error) {
            container.innerHTML = `<div class="registry-empty">Error: ${data.error}</div>`;
            return;
        }

        if (!data.services || Object.keys(data.services).length === 0) {
            container.innerHTML = '<div class="registry-empty">No services registered</div>';
            return;
        }

        const servicesArray = Object.entries(data.services);

        container.innerHTML = `
            <table class="registry-table">
                <thead>
                    <tr>
                        <th>Service ID</th>
                        <th>Type</th>
                        <th>URL</th>
                        <th>Port</th>
                        <th>Status</th>
                        <th>Last Heartbeat</th>
                        <th>Metadata</th>
                    </tr>
                </thead>
                <tbody>
                    ${servicesArray.map(([id, service]) => `
                        <tr>
                            <td><strong>${id}</strong></td>
                            <td><span class="status-badge ${service.status === 'Healthy' ? 'status-running' : 'status-stopped'}">${service.service_type}</span></td>
                            <td>${service.url}</td>
                            <td>${service.port}</td>
                            <td><span class="health-status ${service.status === 'Healthy' ? 'health-healthy' : 'health-unhealthy'}">${service.status}</span></td>
                            <td>${new Date(service.last_heartbeat).toLocaleString()}</td>
                            <td>
                                <div class="metadata-list">
                                    ${Object.entries(service.metadata).map(([key, value]) =>
                                        `<div><strong>${key}:</strong> ${value}</div>`
                                    ).join('')}
                                </div>
                            </td>
                        </tr>
                    `).join('')}
                </tbody>
            </table>
        `;
    } catch (error) {
        console.error('Failed to load registry:', error);
        document.getElementById('registryContainer').innerHTML =
            '<div class="registry-empty">Failed to load registry</div>';
    }
}

// Load logs
async function loadLogs() {
    const service = document.getElementById('logService').value;
    const logsContent = document.getElementById('logsContent');

    logsContent.textContent = 'Loading logs...';

    try {
        const response = await fetch(`/api/logs/${service}`);
        const data = await response.json();

        if (data.error) {
            logsContent.textContent = `Error: ${data.error}`;
        } else {
            logsContent.textContent = data.logs || 'No logs available';
        }
    } catch (error) {
        logsContent.textContent = 'Failed to load logs';
    }
}

// Show toast notification
function showToast(message, type = 'success') {
    const toast = document.getElementById('toast');
    toast.textContent = message;
    toast.className = `toast ${type} show`;

    setTimeout(() => {
        toast.classList.remove('show');
    }, 3000);
}
